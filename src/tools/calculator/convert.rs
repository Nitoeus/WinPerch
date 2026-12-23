//! What the conversion page holds: the kind, two units of it and the amount. Knows nothing about the window.

use crate::calc::{self, Marks};
use crate::input::Input;
use crate::rates::Rates;
use crate::units::{self, KINDS, Kind, Unit};

const LONGEST: usize = 24;

pub struct Convert {
    pub kind: usize,
    /// For each kind the units last used.
    pairs: [[&'static Unit; 2]; KINDS.len()],
    pub amount: Input,
    pub marks: Marks,
    /// A digit typed now begins a new amount.
    pub fresh: bool,
}

impl Convert {
    pub fn new(marks: Marks) -> Self {
        Self { kind: 0, pairs: KINDS.map(Kind::usual), amount: "1".into(), marks, fresh: true }
    }

    pub fn money(&self) -> bool {
        KINDS[self.kind] == Kind::Money
    }

    pub fn unit(&self, side: usize) -> &'static Unit {
        self.pairs[self.kind][side]
    }

    /// The unit of the other side goes over to this one if it is taken from there.
    pub fn set_unit(&mut self, side: usize, unit: &'static Unit) {
        let pair = &mut self.pairs[self.kind];
        if pair[1 - side] == unit {
            pair.swap(0, 1);
        } else {
            pair[side] = unit;
        }
    }

    pub fn turn(&mut self) {
        self.pairs[self.kind].swap(0, 1);
    }

    /// Units offered now: currencies only if there is a rate for them.
    pub fn offered(&self, rates: Option<&Rates>) -> Vec<&'static Unit> {
        KINDS[self.kind].units().filter(|u| rates.is_none_or(|r| units::convert(1.0, u, u, Some(r)).is_some())).collect()
    }

    /// Result as it is shown and as it is copied. None without an amount or a rate.
    pub fn result(&self, rates: Option<&Rates>) -> Option<(String, String)> {
        let amount = calc::number(self.amount.trim_start_matches('-'), self.marks)?;
        let amount = if self.amount.starts_with('-') { -amount } else { amount };
        self.of(amount, rates)
    }

    fn of(&self, amount: f64, rates: Option<&Rates>) -> Option<(String, String)> {
        let v = units::convert(amount, self.unit(0), self.unit(1), rates)?;
        Some(units::written(v, self.unit(1), self.marks))
    }

    /// "1 mi = 1,609344 km"
    pub fn one(&self, rates: Option<&Rates>) -> Option<String> {
        Some(format!("1 {} = {} {}", self.unit(0).sign, self.of(1.0, rates)?.0, self.unit(1).sign))
    }

    /// Writes a sign; what an amount cannot have is ignored.
    pub fn write(&mut self, c: char) -> bool {
        match c {
            '-' | '\u{2212}' => self.negate(),
            '.' | ',' | '0'..='9' => {
                self.begin();
                if !c.is_ascii_digit() && self.amount.contains(self.marks.decimal) {
                    return false;
                }
                return self.amount.write([if c.is_ascii_digit() { c } else { self.marks.decimal }], LONGEST);
            }
            _ => return false,
        }
        true
    }

    fn begin(&mut self) {
        if std::mem::take(&mut self.fresh) {
            self.amount.clear();
        }
    }

    pub fn negate(&mut self) {
        self.fresh = false;
        self.amount = match self.amount.strip_prefix('-') {
            Some(rest) => rest.to_string(),
            None => format!("-{}", &*self.amount),
        }
        .into();
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.trim();
        let less = text.starts_with(['-', '\u{2212}']);
        if let Some(v) = calc::number(text.trim_start_matches(['-', '\u{2212}']), self.marks) {
            self.fresh = false;
            self.amount = calc::write(if less { -v } else { v }, self.marks).into();
        }
    }

    pub fn erase(&mut self) {
        self.fresh = false;
        self.amount.erase();
    }

    pub fn clear(&mut self) {
        self.fresh = false;
        self.amount.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_and_units_are_changed() {
        let rates = Rates::sample();
        let mut c = Convert::new(calc::COMMA);
        let shown = |c: &Convert| c.result(Some(&rates)).map(|r| r.0);
        assert_eq!((shown(&c), c.one(Some(&rates))), (Some("50,00".into()), Some("1 USD = 50,00 TL".into())));
        "20.5,".chars().for_each(|k| _ = c.write(k));
        assert_eq!((&*c.amount, shown(&c)), ("20,5", Some("1.025,00".into())));
        // Without rates nothing is made up.
        assert!(c.result(None).is_none() && c.offered(Some(&rates)).len() == 5 && c.offered(None).len() > 20);
        // Taking the unit of the other side turns them around.
        c.set_unit(0, c.unit(1));
        assert_eq!((c.unit(0).sign, c.unit(1).sign, shown(&c)), ("TL", "USD", Some("0,41".into())));
        c.kind = 3;
        c.clear();
        assert_eq!(shown(&c), None);
        "-40".chars().for_each(|k| _ = c.write(k));
        assert_eq!(shown(&c), Some("-40".into()));
        c.negate();
        assert_eq!((&*c.amount, shown(&c)), ("40", Some("4,444444".into())));
        c.paste(" 1.250,5 ");
        assert_eq!(&*c.amount, "1250,5");
        c.paste("yazı");
        assert_eq!(&*c.amount, "1250,5");
        // Each kind remembers its own.
        c.kind = 0;
        assert_eq!(c.unit(0).sign, "TL");
    }
}
