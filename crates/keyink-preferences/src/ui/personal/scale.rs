use super::*;
use std::fs;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

struct Timer(Instant);

impl Drop for Timer {
    fn drop(&mut self) {
        let ms = self.0.elapsed().as_millis();
        let ok = !std::thread::panicking();
        println!("P05.10B end_unix_ms={} elapsed_ms={ms} success={ok}", now());
    }
}

fn code(mut i: usize) -> String {
    let mut key = [b'a'; 4];
    for byte in key.iter_mut().rev() {
        *byte += (i % 25) as u8;
        i /= 25;
    }
    String::from_utf8(key.to_vec()).unwrap()
}

fn report(rows: usize, stage: &str, mut values: Vec<u128>) {
    assert_eq!(values.len(), 20);
    values.sort_unstable();
    let (p50, p95, max) = (values[9], values[18], values[19]);
    println!("P05.10B rows={rows} stage={stage} n=20 us_p50={p50} p95={p95} max={max}");
}

fn replay(rows: usize) {
    let name = format!("keyink-window-{}-{rows}-{}", std::process::id(), now());
    let root = std::env::temp_dir().join(name);
    fs::create_dir(&root).unwrap();
    let store = Store::new(&root);
    let seed = |data: &mut keyink_dict::compiler::personal::Personal| {
        for i in 0..rows / 10 {
            let key = code(i);
            for j in 0..8 {
                data.edit(&key, &format!("样例{j}"), Edit::Add).unwrap();
            }
            data.edit(&key, "样例7", Edit::Pin).unwrap();
            data.edit(&key, "样例0", Edit::Hide).unwrap();
        }
        Ok(())
    };
    let initial = store.upgrade(0, &root.join("seed"), seed, |_| Ok(()));
    assert_eq!(initial.unwrap().number(), 1);
    let mut ui = Manager::open(&root).unwrap();
    ui.dialog.text(CODE, "aaaa");
    ui.dialog.text(WORD, "样例0");
    let mut total = Vec::new();
    let mut control = Vec::new();
    let mut write = Vec::new();
    let mut refresh = Vec::new();
    for step in 0..44 {
        ui.reopen = matches!(step % 4, 0 | 3);
        let show = step % 2 == 0;
        let offset = match show {
            true => 5,
            false => 4,
        };
        let start = Instant::now();
        ui.command(FIRST_EDIT + offset).unwrap();
        let duration = start.elapsed().as_micros();
        assert_eq!(ui.revision.number(), step + 2);
        assert_eq!(ui.visible.len(), 200);
        let mut first = ui.revision.data().rules().take(10);
        let hidden = first.any(|(c, _, op)| c == "aaaa" && matches!(op, Edit::Hide));
        assert_ne!(hidden, show);
        let disk = fs::read(root.join("personal.v1")).unwrap();
        assert!(ui.revision.export().unwrap() == disk);
        if step >= 4 {
            if ui.reopen {
                control.push(duration);
                continue;
            }
            total.push(duration);
            write.push(ui.timing.0);
            refresh.push(ui.timing.1);
        }
    }
    let active = ui.revision.export().unwrap();
    drop(ui);
    let reopened = store.read().unwrap();
    assert_eq!(reopened.data().rules().count(), rows);
    assert!(reopened.export().unwrap() == active);
    fs::remove_dir_all(root).unwrap();
    report(rows, "reopen", control);
    report(rows, "total", total);
    report(rows, "write", write);
    report(rows, "refresh", refresh);
}

#[test]
fn checked_editor_actions() {
    let _timer = Timer(Instant::now());
    println!("P05.10B start_unix_ms={}", now());
    for rows in [1000, 10_000, 100_000] {
        replay(rows);
    }
}
