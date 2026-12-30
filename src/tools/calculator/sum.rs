//! What the calculator holds: the sum being typed, its result and the earlier ones. Knows nothing about the window.

use crate::calc::{self, Answer, Marks};
use crate::input::Input;

const LONGEST: usize = 120;
/// Earlier sums that are remembered.
pub const MOST: usize = 50;

pub struct Sum {
    pub input: Input,
    pub marks: Marks,
    /// Newest first.
    pub past: Vec<Answer>,
    /// The line shows a result: a number typed now begins a new sum.
    pub fresh: bool,
    /// `=` was asked for but there is no result.
    pub failed: bool,
    /// The sum behind the result on the line, and that result with its digits grouped.
    pub shown: (String, String),
    /// The sum on the line begins with this earlier result: as written, and before rounding.
    first: Option<(String, f64)>,
}

impl Sum {
    pub fn new(marks: Marks) -> Self {
        Self { input: Input::default(), marks, past: Vec::new(), fresh: false, failed: false, shown: Default::default(), first: None }
    }

    /// Writes a sign; letters a sum cannot have are ignored.
    pub fn write(&mut self, c: char) -> bool {
        let c = match c {
            // Whichever the keyboard has.
            '.' | ',' => self.marks.decimal,
            '*' | 'x' | 'X' => '×',
            '/' => '÷',
            '-' => '\u{2212}',
            '0'..='9' | '+' | '×' | '÷' | '\u{2212}' | '^' | '%' | '√' | '(' | ')' => c,
            _ => return false,
        };
        let begins = c.is_ascii_digit() || c == self.marks.decimal || matches!(c, '(' | '√');
        if self.fresh && begins {
            self.clear();
        } else if self.fresh && c == '^' && self.input.starts_with('-') {
            // The power of a negative result, not the negative of a power.
            self.input = format!("({})", &*self.input).into();
        }
        (self.fresh, self.failed) = (false, false);
        self.input.write([c], LONGEST)
    }

    pub fn paste(&mut self, text: &str) {
        if self.fresh {
            self.clear();
        }
        self.failed = false;
        self.input.write(text.trim().chars().map(|c| if c.is_whitespace() { ' ' } else { c }), LONGEST);
    }

    pub fn erase(&mut self) {
        (self.fresh, self.failed) = (false, false);
        self.input.erase();
        if self.input.is_empty() {
            self.first = None;
        }
    }

    pub fn clear(&mut self) {
        self.input.clear();
        (self.fresh, self.failed, self.first) = (false, false, None);
    }

    /// Result of what is on the line so far; none for a number that is its own.
    pub fn result(&self) -> Option<Answer> {
        self.total().filter(|a| a.sum != a.shown)
    }

    fn total(&self) -> Option<Answer> {
        let first = self.first.as_ref().filter(|(text, _)| begins_with(&self.input, text, self.marks));
        calc::total(&self.input, self.marks, first.map(|(_, value)| value.abs()))
    }

    pub fn finish(&mut self) {
        if self.fresh || self.input.trim().is_empty() {
            return;
        }
        let Some(a) = self.total() else {
            self.failed = true;
            return;
        };
        self.show(&a);
        // A number that is its own result is nothing to look back at.
        if a.sum != a.shown {
            self.past.insert(0, a);
            self.past.truncate(MOST);
        }
    }

    fn show(&mut self, a: &Answer) {
        self.input = a.plain.clone().into();
        self.shown = (a.sum.clone(), a.shown.clone());
        self.first = Some((a.plain.trim_start_matches('-').into(), a.value));
        (self.fresh, self.failed) = (true, false);
    }

    /// Goes on from an earlier result.
    pub fn bring_back(&mut self, i: usize) {
        if let Some(a) = self.past.get(i).cloned() {
            self.show(&a);
        }
    }

    /// What Ctrl+C copies: the result if there is one, otherwise the line.
    pub fn copied(&self) -> String {
        if self.fresh { self.input.to_string() } else { self.result().map_or_else(|| self.input.to_string(), |a| a.plain) }
    }
}

/// Is `number` the whole first number on the line?
fn begins_with(line: &str, number: &str, marks: Marks) -> bool {
    let line = line.trim_start_matches(['(', '-', ' ']);
    line.strip_prefix(number).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit() || c == marks.decimal || c == marks.thousands || matches!(c, 'E' | 'e')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &mut Sum, text: &str) -> String {
        for c in text.chars() {
            match c {
                '=' => s.finish(),
                _ => _ = s.write(c),
            }
        }
        s.input.to_string()
    }

    #[test]
    fn results_can_be_continued_or_left() {
        let mut s = Sum::new(calc::COMMA);
        assert_eq!(typed(&mut s, "12.5*4="), "50");
        assert_eq!(typed(&mut s, "+1="), "51");
        // A number begins anew.
        assert_eq!(typed(&mut s, "7"), "7");
        assert_eq!(typed(&mut s, "-9="), "-2");
        assert_eq!(typed(&mut s, "^2="), "4");
        assert_eq!(s.past.iter().map(|a| a.shown.as_str()).collect::<Vec<_>>(), ["4", "-2", "51", "50"]);
        s.bring_back(1);
        assert_eq!(s.shown, ("7 − 9".into(), "-2".into()));
        assert_eq!(typed(&mut s, "*3="), "-6");
    }

    #[test]
    fn nothing_is_lost_to_rounding_between_steps() {
        let mut s = Sum::new(calc::COMMA);
        assert_eq!(typed(&mut s, "1/3=*3="), "1");
        s.clear();
        assert_eq!(typed(&mut s, "-1/3="), "-0,3333333333");
        assert_eq!(typed(&mut s, "*3="), "-1");
        // The same digits typed by hand are just those digits.
        s.clear();
        assert_eq!(typed(&mut s, "0,3333333333*3="), "0,9999999999");
        // More digits after the result make it another number.
        assert_eq!(typed(&mut s, "1/3="), "0,3333333333");
        s.erase();
        assert_eq!(typed(&mut s, "*3="), "0,999999999");
    }

    #[test]
    fn a_number_alone_is_its_own_result() {
        let mut s = Sum::new(calc::COMMA);
        assert!(typed(&mut s, "5") == "5" && s.result().is_none());
        assert_eq!((typed(&mut s, "=").as_str(), s.failed, s.fresh, s.past.len()), ("5", false, true, 0));
        assert_eq!(typed(&mut s, "+1="), "6");
        assert_eq!((typed(&mut s, "50%=").as_str(), s.failed, s.past.len()), ("0,5", false, 2));
        assert_eq!(s.shown, ("50%".into(), "0,5".into()));
    }

    #[test]
    fn mistakes_are_told_and_forgiven() {
        let mut s = Sum::new(calc::POINT);
        assert_eq!(typed(&mut s, "5/0="), "5÷0");
        assert!(s.failed && s.past.is_empty());
        assert_eq!(typed(&mut s, "a!"), "5÷0");
        s.erase();
        assert_eq!(typed(&mut s, "2="), "2.5");
        assert!(!s.failed && s.copied() == "2.5");
        s.paste(" 1,250.5 * 2\n");
        assert_eq!(s.copied(), "2501");
        // Asking again for a finished sum adds nothing.
        s.finish();
        s.finish();
        assert_eq!(s.past.len(), 2);
    }
}
