//! Portable Wubi composition, independent of lookup and commit policy.

/// Normalized input. The adapter handles case, shortcuts and mode switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Letter(char),
    Backspace,
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// No change. The caller can route this input elsewhere.
    Pass,
    Updated,
    Cleared,
    /// A valid fifth letter. The caller still owns this unconsumed input.
    Full(char),
}

/// One context's partial code. Avoid Debug so raw input stays out of logs.
#[derive(Clone, Copy, Default)]
pub struct Buffer {
    bytes: [u8; 4],
    len: usize,
}

impl Buffer {
    pub fn as_str(&self) -> &str {
        // Only ASCII letters can enter the occupied part of the array.
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[must_use]
    pub fn preview(&self, input: Input) -> Change {
        let mut copy = *self;
        copy.apply(input)
    }

    pub fn apply(&mut self, input: Input) -> Change {
        match input {
            Input::Letter(c @ 'a'..='y') => {
                if self.len == self.bytes.len() {
                    return Change::Full(c);
                }
                self.bytes[self.len] = c as u8;
                self.len += 1;
                Change::Updated
            }
            Input::Backspace if self.len > 1 => {
                self.len -= 1;
                self.bytes[self.len] = 0;
                Change::Updated
            }
            Input::Backspace | Input::Escape if self.len != 0 => {
                self.reset();
                Change::Cleared
            }
            _ => Change::Pass,
        }
    }
}
