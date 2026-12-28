//! Candidate presentation in a single screen coordinate space.
pub struct Panel {
    pub(crate) lines: Vec<String>,
}

impl Panel {
    pub fn sample(count: u8) -> Self {
        let mut lines = vec!["aaaa    1/2".to_owned()];
        for label in ["1. 键墨", "2. 五笔", "3. 输入"].iter().take(count.into()) {
            lines.push((*label).to_owned());
        }
        Self { lines }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

/// Prefer below, then above. Hide when neither side fits without covering text.
pub fn place(caret: Rect, work: Rect, dpi: u32, rows: usize) -> Option<Rect> {
    if rows > 6 {
        return None;
    }
    layout(caret, work, dpi, rows, false)
}

pub fn layout(caret: Rect, work: Rect, dpi: u32, lines: usize, horizontal: bool) -> Option<Rect> {
    styled(
        caret,
        work,
        dpi,
        lines,
        horizontal,
        &crate::settings::Settings::default(),
    )
}

pub fn styled(
    caret: Rect,
    work: Rect,
    dpi: u32,
    lines: usize,
    horizontal: bool,
    settings: &crate::settings::Settings,
) -> Option<Rect> {
    if !(48..=768).contains(&dpi)
        || !(1..=10).contains(&lines)
        || caret.left > caret.right
        || caret.top >= caret.bottom
        || caret.left < work.left
        || caret.left >= work.right
        || caret.top < work.top
        || caret.bottom > work.bottom
    {
        return None;
    }
    let scale = |n: i32| (n * dpi as i32 + 48) / 96;
    let (rows, desired) = if horizontal {
        (lines.min(2), (110 * (lines as i32 - 1)).max(320))
    } else {
        (lines, 320)
    };
    let width = scale(desired).min(work.right.checked_sub(work.left)?);
    if width < scale(96) {
        return None;
    }
    let height = scale(2 * i32::from(settings.padding))
        + scale(i32::from(settings.font_size) + 12) * rows as i32;
    let gap = scale(4);
    let left = caret.left.min(work.right.checked_sub(width)?);
    let below = caret.bottom.checked_add(gap);
    let top = match below {
        Some(y) if y.checked_add(height).is_some_and(|b| b <= work.bottom) => y,
        _ => caret.top.checked_sub(gap)?.checked_sub(height)?,
    };
    if top < work.top {
        return None;
    }
    Some(Rect::new(left, top, left + width, top + height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::{Driver, Step};
    use crate::{Access, Bridge, Key};
    use keyink_core::session::{Fifth, Policy, Snapshot, Unique};
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    struct Data(Vec<String>);

    impl Snapshot for Data {
        fn lookup(&self, code: &str) -> &[String] {
            if code == "a" {
                return &self.0;
            }
            &[]
        }
    }

    #[test]
    fn pages_follow_live_ticket_and_focus() {
        let data = Arc::new(Data("甲乙丙丁戊𡎚".chars().map(String::from).collect()));
        let policy = Policy {
            unique: Unique::Manual,
            fifth: Fifth::Visible,
        };
        let bridge = Bridge::new(data, NonZeroUsize::new(5).unwrap(), policy);
        let driver = Driver::new(bridge);
        let focus = driver.focus(Access::Editable);
        assert!(driver.panel(&focus).is_none());
        driver.press(&focus, Key::Virtual(65));
        let first = driver.panel(&focus).unwrap();
        assert_eq!(first.lines[0], "a    1/2");
        assert_eq!(first.lines[5], "5. 戊");
        driver.press(&focus, Key::Virtual(34));
        let last = driver.panel(&focus).unwrap();
        assert_eq!(last.lines, ["a    2/2", "1. 𡎚"]);
        let Step::Edit(ticket) = driver.press(&focus, Key::Virtual(32)) else {
            panic!("expected ticket");
        };
        assert!(driver.panel(&focus).is_none());
        ticket.deny();
        assert_eq!(driver.panel(&focus).unwrap().lines, last.lines);
        driver.press(&focus, Key::Virtual(33));
        assert_eq!(driver.panel(&focus).unwrap().lines, first.lines);
        driver.blur(&focus);
        assert!(driver.panel(&focus).is_none());
        let private = driver.focus(Access::Sensitive);
        driver.press(&private, Key::Virtual(65));
        assert!(driver.panel(&private).is_none());
    }

    #[test]
    fn monitor_corners_fit_without_covering_caret() {
        let mut cases = 0;
        for work in [
            Rect::new(-1920, -120, 0, 920),
            Rect::new(0, 40, 1920, 1080),
            Rect::new(480, -1440, 3040, -40),
        ] {
            for dpi in [96, 120, 144, 168, 192] {
                for rows in 1..=6 {
                    for x in [work.left, work.right - 1] {
                        for y in [work.top, work.bottom - 24] {
                            let caret = Rect::new(x, y, x, y + 24);
                            let panel = place(caret, work, dpi, rows).unwrap();
                            assert!(panel.left >= work.left && panel.right <= work.right);
                            assert!(panel.top >= work.top && panel.bottom <= work.bottom);
                            assert!(panel.bottom < caret.top || panel.top > caret.bottom);
                            assert!(panel.left < panel.right && panel.top < panel.bottom);
                            cases += 1;
                        }
                    }
                }
                let seam = Rect::new(work.right, work.top, work.right, work.top + 24);
                assert!(place(seam, work, dpi, 1).is_none());
            }
        }
        assert_eq!(cases, 360);
    }

    #[test]
    fn appearance_scales_before_placement() {
        let settings = crate::settings::Settings {
            font_size: 28,
            padding: 16,
            ..Default::default()
        };
        let work = Rect::new(0, 0, 900, 800);
        let caret = Rect::new(880, 765, 881, 788);
        for dpi in [96, 144, 192] {
            let rect = styled(caret, work, dpi, 4, false, &settings).unwrap();
            assert_eq!(rect.bottom - rect.top, 192 * dpi as i32 / 96);
            assert_eq!(rect.right, 900);
            assert!(rect.bottom < caret.top);
            assert!(styled(caret, work, dpi, 11, false, &settings).is_none());
        }
    }

    #[test]
    fn nine_candidates_fit_in_two_rows_or_ten() {
        let work = Rect::new(0, 0, 800, 600);
        let caret = Rect::new(780, 2, 781, 20);
        let row = layout(caret, work, 96, 10, true).unwrap();
        assert_eq!(row.right - row.left, 800);
        assert_eq!(row.bottom - row.top, 68);
        let column = layout(caret, work, 96, 10, false).unwrap();
        assert_eq!(column.bottom - column.top, 292);
        assert!(layout(caret, work, 96, 11, true).is_none());
    }

    #[test]
    fn bottom_overflow_still_allows_placement_above() {
        let work = Rect::new(0, i32::MAX - 800, 800, i32::MAX);
        let caret = Rect::new(4, i32::MAX - 40, 4, i32::MAX - 20);
        let panel = place(caret, work, 96, 6).unwrap();
        assert_eq!(panel.bottom, caret.top - 4);
        assert!(panel.top >= work.top);
    }

    #[test]
    fn placement_flips_clamps_and_rejects_stale_geometry() {
        let work = Rect::new(-1920, -200, 0, 880);
        let edge = Rect::new(-4, 820, -4, 844);
        let normal = place(edge, work, 96, 6).unwrap();
        assert_eq!(normal.right, 0);
        assert_eq!(normal.bottom, 816);
        let large = place(edge, work, 144, 6).unwrap();
        assert_eq!(large.left * 2, normal.left * 3);
        assert_eq!(large.bottom, 814);
        let top = Rect::new(-1920, -200, -1919, -178);
        assert_eq!(place(top, work, 96, 2).unwrap().top, -174);
        assert!(place(edge, work, 0, 6).is_none());
        assert!(place(edge, work, 96, 7).is_none());
        assert!(place(edge, top, 96, 2).is_none());
        assert!(place(top, top, 96, 2).is_none());
        let invalid = Rect::new(i32::MAX, 0, i32::MIN, 1);
        assert!(place(invalid, work, 96, 2).is_none());
    }
}
