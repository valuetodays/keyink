use keyink_core::routing::Language;
use keyink_core::session::{Commit, Fifth, Outcome, Policy, Snapshot, Ticket, Unique};
use keyink_windows::{Access, Bridge, Focus, Key};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Fixture([String; 7]);

impl Snapshot for Fixture {
    fn lookup(&self, code: &str) -> &[String] {
        match code {
            "a" => &self.0[..2],
            "bbbb" => &self.0[2..3],
            "cccc" => &self.0[3..6],
            "d" => &self.0[6..],
            _ => &[],
        }
    }
}

struct Replay {
    bridge: Bridge<Fixture>,
    focus: Focus,
    writes: usize,
}

fn vk(byte: u8) -> Key {
    Key::Virtual(byte.into())
}

impl Replay {
    fn new() -> Self {
        let data = Fixture(["甲", "乙", "丙", "丁", "戊", "己", "庚"].map(String::from));
        let policy = Policy {
            unique: Unique::Auto,
            fifth: Fifth::Visible,
        };
        let mut bridge = Bridge::new(Arc::new(data), NonZeroUsize::new(2).unwrap(), policy);
        let focus = bridge.focus(Access::Editable);
        Self {
            bridge,
            focus,
            writes: 0,
        }
    }

    fn deliver(&mut self, key: Key, owned: bool) -> Outcome {
        for _ in 0..2 {
            assert_eq!(self.bridge.test(&self.focus, key), owned);
        }
        self.bridge.press(&self.focus, key)
    }

    fn expect(&mut self, key: Key, expected: Outcome) {
        let actual = self.deliver(key, expected != Outcome::Pass);
        assert!(actual == expected, "unexpected routing outcome");
    }

    fn type_code(&mut self, keys: &[u8]) {
        for &key in keys {
            self.expect(vk(key), Outcome::Updated);
        }
    }

    fn request(&mut self, key: Key) -> Ticket {
        let Outcome::Submit(ticket) = self.deliver(key, true) else {
            panic!("missing submission");
        };
        ticket
    }

    fn stale(&mut self, ticket: &Ticket) {
        let result = self.bridge.finish(&self.focus, ticket, |_| unreachable!());
        assert_eq!(result, Commit::Stale);
    }

    fn write(&mut self, key: Key, expected: &str) {
        let ticket = self.request(key);
        let result = self.bridge.finish(&self.focus, &ticket, |text| {
            assert!(text == expected, "unexpected submission");
            self.writes += 1;
            true
        });
        assert_eq!(result, Commit::Applied);
        self.stale(&ticket);
    }

    fn second_page(&mut self) {
        self.type_code(b"CCCC");
        self.expect(vk(0x22), Outcome::Updated);
        self.check_page();
    }

    fn check_page(&self) {
        let view = self.bridge.view(&self.focus).unwrap();
        assert!(view.code == "cccc" && view.items == ["己"]);
    }
}

#[test]
fn continuous_input_preserves_order_and_write_count() {
    let mut r = Replay::new();
    for round in 1..=1000 {
        r.type_code(b"A");
        r.write(vk(b' '), "甲");
        r.type_code(b"A");
        r.write(vk(b'2'), "乙");
        r.type_code(b"BBB");
        r.write(vk(b'B'), "丙");
        r.second_page();
        r.write(vk(b'D'), "己");
        assert!(r.bridge.view(&r.focus).unwrap().code == "d");
        r.write(vk(b' '), "庚");
        r.type_code(b"XXXX");
        assert!(r.bridge.view(&r.focus).unwrap().empty_code);
        r.type_code(b"A");
        r.write(Key::Mark(','), "甲，");
        r.type_code(b"AX");
        r.expect(vk(0x08), Outcome::Updated);
        r.write(vk(0x0d), "a");
        r.type_code(b"A");
        r.expect(vk(0x1b), Outcome::Cleared);
        r.type_code(b"A");
        r.expect(Key::Shortcut, Outcome::Pass);
        assert!(r.bridge.view(&r.focus).is_none());
        r.expect(Key::ShiftTap, Outcome::Switched(Language::English));
        r.expect(vk(b'A'), Outcome::Pass);
        r.expect(Key::ShiftTap, Outcome::Switched(Language::Chinese));
        assert!(r.bridge.view(&r.focus).is_none());
        assert_eq!(r.writes, round * 7);
    }
}

#[test]
fn rejected_rollover_returns_one_key_and_keeps_the_visible_page() {
    let mut r = Replay::new();
    r.second_page();
    let ticket = r.request(vk(b'D'));
    let mut attempted = false;
    let result = r.bridge.finish(&r.focus, &ticket, |text| {
        assert!(text == "己");
        attempted = true;
        false
    });
    assert!(attempted);
    assert!(result == Commit::Unconsumed('d'));
    r.stale(&ticket);
    r.check_page();
    r.write(vk(b'D'), "己");
    r.write(vk(b' '), "庚");
    assert_eq!(r.writes, 2);
}

#[test]
fn access_changes_isolate_pending_writes() {
    let mut r = Replay::new();
    r.type_code(b"A");
    let old = r.focus.clone();
    let ticket = r.request(vk(b' '));
    for access in [Access::Sensitive, Access::Unknown, Access::ReadOnly] {
        r.focus = r.bridge.focus(access);
        r.expect(vk(b'A'), Outcome::Pass);
        assert!(r.bridge.view(&r.focus).is_none());
        r.stale(&ticket);
    }
    r.focus = r.bridge.focus(Access::Editable);
    r.type_code(b"A");
    let current = r.request(vk(b'2'));
    let late = r.bridge.finish(&old, &ticket, |_| unreachable!());
    assert_eq!(late, Commit::Stale);
    r.stale(&ticket);
    let result = r.bridge.finish(&r.focus, &current, |text| {
        assert!(text == "乙");
        r.writes += 1;
        true
    });
    assert_eq!(result, Commit::Applied);
    assert_eq!(r.writes, 1);
    r.stale(&current);
}
