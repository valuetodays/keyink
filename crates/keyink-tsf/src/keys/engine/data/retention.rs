//! Test-only lifetime probe. Never log source paths, keys or candidate text.
use super::Data;
use keyink_core::composition::Input;
use keyink_core::session::{Commit, Event, Fifth, Outcome, Policy, Session, Unique};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::num::NonZeroUsize;
use std::sync::Arc;

#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak_working: usize,
    working: usize,
    quotas: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn K32GetProcessMemoryInfo(process: *mut c_void, out: *mut Counters, size: u32) -> i32;
}

fn sample(cycle: usize, phase: &str, cached: usize) {
    let size = size_of::<Counters>() as u32;
    let mut counters = Counters {
        size,
        ..Default::default()
    };
    // SAFETY: PROCESS_MEMORY_COUNTERS_EX layout, writable for this call only.
    // The current-process pseudo handle is borrowed and must not be closed.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    assert_ne!(ok, 0);
    let private = counters.private / 1024;
    let working = counters.working / 1024;
    println!("CACHE {cycle} {phase} rows={cached} private={private} working={working}");
}

fn count(data: &Data) -> usize {
    data.rows.iter().filter(|r| r.items.get().is_some()).count()
}

fn submit(session: &mut Session<Data>, code: &str, expected: &str) {
    for c in code.chars() {
        let result = session.handle(Event::Edit(Input::Letter(c)));
        assert_eq!(result, Outcome::Updated);
        std::hint::black_box(session.page());
    }
    let Outcome::Submit(ticket) = session.handle(Event::Select(1)) else {
        panic!("missing selection");
    };
    let mut writes = 0;
    let result = session.complete(&ticket, |text| {
        writes += 1;
        text == expected
    });
    assert_eq!(result, Commit::Applied);
    assert_eq!(writes, 1);
    assert!(session.code().is_empty() && !session.has_pending());
}

fn replay(data: &Arc<Data>, body: &str, cycle: usize, repeats: usize) {
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Visible,
    };
    let mut session = Session::new(data.clone(), NonZeroUsize::new(5).unwrap(), policy);
    submit(&mut session, "qvlf", "急转");
    let hot = count(data);
    sample(cycle, "first", hot);
    for _ in 0..repeats {
        submit(&mut session, "qvlf", "急转");
    }
    assert_eq!(count(data), hot);
    sample(cycle, "hot", hot);
    for pass in 1..=2 {
        let mut commits = 0;
        for line in body.lines().skip(1) {
            let mut fields = line.split('\t');
            let code = fields.next().unwrap();
            submit(&mut session, code, fields.next().unwrap());
            commits += 1;
            if pass == 1 && matches!(commits, 1000 | 10000) {
                sample(cycle, &commits.to_string(), count(data));
            }
        }
        assert_eq!(commits, data.rows.len());
        assert_eq!(count(data), commits);
        sample(cycle, &format!("pass{pass}"), commits);
    }
}

#[test]
fn cache_lifetime() {
    let path = std::env::var_os("KEYINK_CACHE_TRIAL");
    let full = path.is_some();
    let bytes = match path {
        Some(path) => {
            assert_eq!(std::fs::metadata(&path).unwrap().len(), 1_324_573);
            let bytes = std::fs::read(path).unwrap();
            let (digest, body) = bytes.split_at(32);
            assert!(digest == &Sha256::digest(body)[..]);
            body.to_vec()
        }
        None => {
            let fixture = "keyink-v1\nqvlf\t急转\t乙\na\t甲\nxy\t𡎚\n";
            fixture.as_bytes().to_vec()
        }
    };
    let body = std::str::from_utf8(&bytes).unwrap();
    let (total, repeats) = match full {
        true => (99054, 100000),
        false => (3, 100),
    };
    let mut initial = None;
    for cycle in 1..=3 {
        sample(cycle, "before", 0);
        let raw = crate::allocate(&crate::INSTANCE_TABLE.base);
        let processor = raw.cast::<crate::Object>();
        // SAFETY: this thread owns the single primary reference until Release.
        // No activation or foreign callbacks. The buffer outlives the bind call.
        let hr = unsafe { crate::KeyInkBindSnapshot(raw, bytes.as_ptr(), bytes.len()) };
        assert_eq!(hr, crate::S_OK);
        let weak = {
            // SAFETY: still holding the sole reference. Restore the engine before release.
            let slot = unsafe { &(*processor).keys.engine };
            let engine = slot.take().unwrap();
            let data = engine.data.clone();
            slot.set(Some(engine));
            assert_eq!(data.rows.len(), total);
            let ready = count(&data);
            assert_eq!(*initial.get_or_insert(ready), ready);
            assert!(ready < total);
            sample(cycle, "bound", ready);
            replay(&data, body, cycle, repeats);
            Arc::downgrade(&data)
        };
        assert!(weak.upgrade().is_some());
        // SAFETY: consume the sole reference. Never access processor again.
        assert_eq!(unsafe { crate::release(processor) }, 0);
        assert!(weak.upgrade().is_none());
        drop(weak);
        sample(cycle, "released", 0);
    }
    if full {
        println!("CACHE full cycles=3 OK");
    }
}
