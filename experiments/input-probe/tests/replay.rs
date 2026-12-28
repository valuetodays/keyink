use keyink_input_probe::{Action, Key, Session};

fn compose(session: &mut Session) {
    for _ in 0..4 {
        assert!(session.would_handle(Key::A));
        assert!(session.would_handle(Key::A));
        assert_eq!(session.press(Key::A), Action::Consumed);
    }
}

fn submit(session: &mut Session) -> u64 {
    compose(session);
    match session.press(Key::Space) {
        Action::RequestEdit(token) => token,
        other => panic!("missing edit: {other:?}"),
    }
}

#[test]
fn repeated_probe_and_callback_commit_once() {
    let mut session = Session::default();
    let token = submit(&mut session);
    let mut text = String::new();
    assert!(session.complete(token, |value| {
        text.push_str(value);
        true
    }));
    assert!(!session.complete(token, |_| panic!("duplicate edit")));
    assert_eq!(text, "工");
    assert_eq!(session.press(Key::Space), Action::Pass);
}

#[test]
fn old_callback_cannot_write_into_new_focus() {
    let mut session = Session::default();
    let old = submit(&mut session);
    session.reset_context();
    let current = submit(&mut session);
    assert_ne!(current, old);
    assert!(!session.complete(old, |_| panic!("stale edit")));
    assert!(session.complete(current, |text| text == "工"));
}

#[test]
fn rejected_edit_is_not_replayed() {
    let mut session = Session::default();
    let first = submit(&mut session);
    assert!(!session.complete(first, |_| false));
    assert!(!session.complete(first, |_| panic!("retry")));
    let second = submit(&mut session);
    assert!(session.complete(second, |_| true));
}

#[test]
fn escape_cancels_composition_and_queued_edit() {
    let mut session = Session::default();
    assert_eq!(session.press(Key::Escape), Action::Pass);
    compose(&mut session);
    assert_eq!(session.press(Key::Escape), Action::Consumed);
    assert_eq!(session.press(Key::Space), Action::Pass);
    let token = submit(&mut session);
    assert_eq!(session.press(Key::Escape), Action::Consumed);
    assert!(!session.complete(token, |_| panic!("cancelled edit")));
}

#[test]
fn shortcut_and_non_target_key_pass_without_stale_prefix() {
    for key in [Key::Shortcut, Key::Other] {
        let mut session = Session::default();
        compose(&mut session);
        assert!(!session.would_handle(key));
        assert_eq!(session.press(key), Action::Pass);
        assert_eq!(session.press(Key::Space), Action::Pass);
        let token = submit(&mut session);
        assert_eq!(session.press(key), Action::Pass);
        assert!(!session.complete(token, |_| panic!("reordered edit")));
    }
}

#[test]
fn short_prefix_fifth_key_and_backspace_are_bounded() {
    let mut session = Session::default();
    assert_eq!(session.press(Key::Backspace), Action::Pass);
    compose(&mut session);
    assert_eq!(session.press(Key::Backspace), Action::Consumed);
    assert_eq!(session.press(Key::Space), Action::Pass);
    compose(&mut session);
    assert_eq!(session.press(Key::A), Action::Pass);
    assert_eq!(session.press(Key::Space), Action::Pass);
}

#[test]
fn focus_loss_while_composing_discards_prefix() {
    let mut session = Session::default();
    compose(&mut session);
    session.reset_context();
    assert_eq!(session.press(Key::Space), Action::Pass);
}

#[test]
fn two_sessions_cannot_consume_each_others_requests() {
    let mut first = Session::default();
    let mut second = Session::default();
    let a = submit(&mut first);
    let b = submit(&mut second);
    assert!(!second.complete(a, |_| panic!("wrong session")));
    assert!(first.complete(a, |_| true));
    assert!(second.complete(b, |_| true));
}
