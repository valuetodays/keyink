//! Semantic routing only. No physical shortcuts are installed here.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Chinese,
    English,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Cancel,
    Original,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marks {
    Ascii,
    Chinese,
}

/// DEC-09 applies to supported marks during Chinese composition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkPolicy {
    #[default]
    Visible,
    MarkOnly,
    Wait,
}

impl Marks {
    pub(crate) fn translate(self, key: char) -> Option<char> {
        if self == Self::Ascii {
            return None;
        }
        Some(match key {
            ',' => '，',
            '.' => '。',
            '!' => '！',
            '?' => '？',
            ';' => '；',
            ':' => '：',
            '(' => '（',
            ')' => '）',
            _ => return None,
        })
    }
}

/// One normalized Shift stream. Ignore OS auto-repeat before calling press.
/// Interrupt on any chord, including the opposite Shift. Reset on focus loss.
#[derive(Default)]
pub struct ShiftTap {
    down: bool,
    eligible: bool,
}

impl ShiftTap {
    pub fn press(&mut self, other_modifiers: bool) {
        self.eligible = !self.down && !other_modifiers;
        self.down = true;
    }

    pub fn interrupt(&mut self) {
        self.eligible = false;
    }

    #[must_use]
    pub fn release(&mut self) -> bool {
        let toggle = self.eligible;
        self.reset();
        toggle
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
