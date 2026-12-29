use super::*;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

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
        println!("P05.12E end_unix_ms={} elapsed_ms={ms} success={ok}", now());
    }
}

#[cfg(target_os = "linux")]
fn metrics() -> [u64; 3] {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    ["VmRSS:", "VmHWM:", "RssAnon:"].map(|name| {
        let line = status.lines().find(|s| s.starts_with(name)).unwrap();
        let mut fields = line.split_whitespace().skip(1);
        let kib = fields.next().unwrap().parse::<u64>().unwrap();
        assert_eq!(fields.next(), Some("kB"));
        kib * 1024
    })
}

#[cfg(windows)]
fn metrics() -> [u64; 3] {
    let pid = std::process::id();
    let query = format!(
        "$p = Get-Process -Id {pid} -ErrorAction Stop; \
         $p.WorkingSet64; $p.PeakWorkingSet64; $p.PrivateMemorySize64"
    );
    let result = Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()
        .unwrap();
    assert!(result.status.success());
    let output = String::from_utf8(result.stdout).unwrap();
    let mut lines = output.lines();
    let values = std::array::from_fn(|_| lines.next().unwrap().trim().parse().unwrap());
    assert!(lines.next().is_none());
    values
}

fn point(step: usize, phase: &str) {
    let [rss, peak, extra] = metrics();
    assert!(rss > 0 && peak > 0 && extra > 0);
    println!("P05.12E step={step} phase={phase} rss={rss} peak={peak} extra={extra}");
}

fn worker(mode: &str) {
    let parse = match mode {
        "tree" => tree_parse,
        "hash" => Revision::parse,
        _ => panic!("unexpected parser"),
    };
    let mut input = std::io::stdin().lock();
    let mut header = [0; 8];
    input.read_exact(&mut header).unwrap();
    let rows = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
    assert!(matches!(rows, 100 | 1000 | 10_000 | 100_000));
    assert!(size <= DATA_LIMIT);
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes).unwrap();
    println!();
    point(0, "base");
    let limit = match cfg!(debug_assertions) {
        true => 1,
        false => 100,
    };
    for step in 1..=limit {
        let revision = parse(&bytes).unwrap();
        assert_eq!(revision.number(), 1);
        assert_eq!(revision.data().rules().count(), rows);
        let sample = matches!(step, 1 | 10 | 25 | 50 | 75 | 100);
        if sample {
            point(step, "held");
        }
        drop(revision);
        if sample {
            point(step, "drop");
        }
    }
    if !cfg!(debug_assertions) {
        std::thread::sleep(Duration::from_secs(5));
    }
    point(limit, "idle");
    assert!(parse(&bytes).unwrap().export().unwrap() == bytes);
}

fn run(rows: usize, mode: &str, round: usize, bytes: &[u8]) {
    let test = module_path!().split_once("::").unwrap().1;
    let name = format!("{test}::isolated_parse_memory");
    let start = Instant::now();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--nocapture"])
        .env("KEYINK_MEMORY_CHILD", mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    for value in [rows, bytes.len()] {
        let size = u32::try_from(value).unwrap();
        pipe.write_all(&size.to_le_bytes()).unwrap();
    }
    pipe.write_all(bytes).unwrap();
    drop(pipe);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let log = String::from_utf8(output.stdout).unwrap();
    let prefix = format!("P05.12E rows={rows} mode={mode} round={round}");
    let mut phases = Vec::new();
    for line in log.lines() {
        if let Some(data) = line.strip_prefix("P05.12E step=") {
            println!("{prefix} step={data}");
            let (phase, _) = data.split_once(" rss=").unwrap();
            phases.push(phase);
        }
    }
    let mut expected = vec![String::from("0 phase=base")];
    let steps: &[usize] = match cfg!(debug_assertions) {
        true => &[1],
        false => &[1, 10, 25, 50, 75, 100],
    };
    for step in steps {
        expected.push(format!("{step} phase=held"));
        expected.push(format!("{step} phase=drop"));
    }
    expected.push(format!("{} phase=idle", steps.last().unwrap()));
    assert_eq!(phases, expected);
    let count = phases.len();
    let ms = start.elapsed().as_millis();
    println!("{prefix} samples={count} elapsed_ms={ms}");
}

fn compare(rows: usize) {
    let mut data = Personal::default();
    for i in 0..rows / 10 {
        let key = profile::code(i);
        for j in 0..8 {
            data.edit(&key, &format!("样例{j}"), Edit::Add).unwrap();
        }
        data.edit(&key, "样例7", Edit::Pin).unwrap();
        data.edit(&key, "样例0", Edit::Hide).unwrap();
    }
    let bytes = Revision { number: 1, data }.export().unwrap();
    run(rows, "tree", 1, &bytes);
    run(rows, "hash", 1, &bytes);
    if rows == 100_000 {
        run(rows, "hash", 2, &bytes);
        run(rows, "tree", 2, &bytes);
    }
}

#[test]
fn isolated_parse_memory() {
    if let Ok(mode) = std::env::var("KEYINK_MEMORY_CHILD") {
        worker(&mode);
        return;
    }
    let _timer = Timer(Instant::now());
    println!("P05.12E start_unix_ms={}", now());
    if cfg!(debug_assertions) {
        compare(100);
    } else {
        for rows in [1000, 10_000, 100_000] {
            compare(rows);
        }
    }
}
