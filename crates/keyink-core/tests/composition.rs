use keyink_core::composition::{Buffer, Change, Input};

#[test]
fn replay_changes_and_passes() {
    use Change::*;
    use Input::*;
    let mut buffer = Buffer::default();
    let trace = [
        (Backspace, Pass, ""),
        (Escape, Pass, ""),
        (Letter('q'), Updated, "q"),
        (Letter('a'), Updated, "qa"),
        (Backspace, Updated, "q"),
        (Backspace, Cleared, ""),
        (Letter('y'), Updated, "y"),
        (Escape, Cleared, ""),
        (Escape, Pass, ""),
    ];
    for (key, expected, code) in trace {
        assert_eq!(buffer.apply(key), expected);
        assert_eq!(buffer.as_str(), code);
    }
}

#[test]
fn fifth_letter_is_not_lost_or_committed() {
    let mut buffer = Buffer::default();
    for key in "abcd".chars() {
        assert_eq!(buffer.apply(Input::Letter(key)), Change::Updated);
    }
    assert_eq!(buffer.apply(Input::Letter('x')), Change::Full('x'));
    assert_eq!(buffer.as_str(), "abcd");
    assert_eq!(buffer.apply(Input::Backspace), Change::Updated);
    assert_eq!(buffer.apply(Input::Letter('x')), Change::Updated);
    assert_eq!(buffer.as_str(), "abcx");
}

#[test]
fn reserved_keys_and_non_ascii_never_enter_the_buffer() {
    let mut buffer = Buffer::default();
    buffer.apply(Input::Letter('a'));
    for key in ['z', 'A', '0', ' ', '\0', '汉', '𬭤', 'ß', 'ａ'] {
        assert_eq!(buffer.apply(Input::Letter(key)), Change::Pass);
        assert_eq!(buffer.as_str(), "a");
    }
    for key in 'a'..='y' {
        assert_eq!(buffer.preview(Input::Letter(key)), Change::Updated);
    }
    assert_eq!(buffer.as_str(), "a");
}

#[test]
fn resetting_one_context_does_not_touch_another() {
    let mut first = Buffer::default();
    let mut second = Buffer::default();
    first.apply(Input::Letter('q'));
    second.apply(Input::Letter('w'));
    first.reset();
    first.reset();
    assert_eq!(first.as_str(), "");
    assert_eq!(second.as_str(), "w");
}

#[test]
fn exhaustive_short_traces_match_a_string_model() {
    use Input::*;
    let keys = [Letter('a'), Letter('y'), Letter('z'), Backspace, Escape];
    for mut index in 0..5_usize.pow(7) {
        let mut expected = String::new();
        let mut buffer = Buffer::default();
        for _ in 0..7 {
            let key = keys[index % keys.len()];
            index /= keys.len();
            match key {
                Letter(c @ ('a' | 'y')) if expected.len() < 4 => expected.push(c),
                Backspace => {
                    expected.pop();
                }
                Escape => expected.clear(),
                _ => {}
            }
            let before = buffer.as_str().to_owned();
            let predicted = buffer.preview(key);
            assert_eq!(buffer.preview(key), predicted);
            assert_eq!(buffer.as_str(), before);
            assert_eq!(buffer.apply(key), predicted);
            assert_eq!(buffer.as_str(), expected);
        }
    }
}
