//! Works out sums typed into the search and the calculator: `125*8`, `(3,5+2)/4`, `2^10`, `√16`, `200+15%`.

/// Longer texts are not sums. Also bounds how deep brackets can go.
const LONGEST: usize = 120;
/// Digits a result is trusted to.
const DIGITS: i32 = 15;

#[derive(Clone, PartialEq, Debug)]
pub struct Answer {
    /// The sum as it was understood.
    pub sum: String,
    /// The result, with thousands apart.
    pub shown: String,
    /// The result as it goes to the clipboard.
    pub plain: String,
    /// The result before rounding.
    pub value: f64,
}

/// How numbers are written.
#[derive(Clone, Copy, PartialEq)]
pub struct Marks {
    pub decimal: char,
    pub thousands: char,
}

pub const COMMA: Marks = Marks { decimal: ',', thousands: '.' };
pub const POINT: Marks = Marks { decimal: '.', thousands: ',' };

/// For the search: None if the text is not a sum or has no result. A number or a date on its own is looked for, not
/// worked out.
pub fn answer(text: &str, marks: Marks) -> Option<Answer> {
    work_out(text, marks, None).filter(|(_, steps)| *steps > 0 && !is_date(bare(text))).map(|(a, _)| a)
}

/// For the calculator, where a number on its own has a result too. `first`: an earlier result, before rounding, that
/// stands in for the first number.
pub fn total(text: &str, marks: Marks, first: Option<f64>) -> Option<Answer> {
    work_out(text, marks, first).map(|(a, _)| a)
}

fn bare(text: &str) -> &str {
    text.trim().trim_end_matches('=').trim_end()
}

/// Also tells how many operations it took.
fn work_out(text: &str, marks: Marks, first: Option<f64>) -> Option<(Answer, usize)> {
    let text = bare(text);
    if text.chars().count() > LONGEST {
        return None;
    }
    let mut tokens = tokens(text, marks)?;
    let sum = spell(&tokens, marks);
    if let (Some(exact), Some(Token::Number(n))) = (first, tokens.iter_mut().find(|t| matches!(t, Token::Number(_)))) {
        *n = exact;
    }
    let mut p = Parser { tokens: &tokens, at: 0, steps: 0 };
    let value = p.sum()?;
    if p.at < tokens.len() || !value.is_finite() {
        return None;
    }
    let plain = write(value, marks);
    Some((Answer { sum, shown: grouped(&plain, marks), plain, value }, p.steps))
}

/// `22/12/2026` and `2026-12-22` are looked for in file names.
fn is_date(text: &str) -> bool {
    ['-', '/'].iter().any(|mark| {
        let parts: Vec<&str> = text.split(*mark).collect();
        let short = |s: &str| (1..=2).contains(&s.len());
        let digits = parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()));
        digits && matches!(parts[..], [a, b, c] if short(b) && (a.len() == 4 && short(c) || short(a) && c.len() == 4))
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Token {
    Number(f64),
    /// One of `+ - * / ^ % √ ( )`.
    Sign(char),
}

fn tokens(text: &str, marks: Marks) -> Option<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let (mut all, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() || c == '.' || c == ',' {
            let end = chars[i..].iter().position(|c| !c.is_ascii_digit() && !matches!(c, '.' | ',')).map_or(chars.len(), |n| i + n);
            let n = number(&chars[i..end].iter().collect::<String>(), marks)?;
            let (n, end) = powered(n, &chars, end)?;
            all.push(Token::Number(n));
            i = end;
            continue;
        }
        i += 1;
        all.push(Token::Sign(match c {
            c if c.is_whitespace() => continue,
            '+' | '/' | '^' | '%' | '√' | '(' | ')' => c,
            '-' | '\u{2212}' | '–' => '-',
            '*' | '×' | '·' | 'x' | 'X' => '*',
            '÷' => '/',
            _ => return None,
        }));
    }
    Some(all)
}

/// The number with the power of ten written after it, as in `1,2E15`, and where it ends.
fn powered(n: f64, chars: &[char], end: usize) -> Option<(f64, usize)> {
    if !matches!(chars.get(end), Some('E' | 'e')) {
        return Some((n, end));
    }
    let digits = end + 1 + matches!(chars.get(end + 1), Some('+' | '-')) as usize;
    let to = chars[digits.min(chars.len())..].iter().position(|c| !c.is_ascii_digit()).map_or(chars.len(), |i| digits + i);
    let power: i32 = chars[end + 1..to].iter().collect::<String>().parse().ok()?;
    Some((format!("{n}e{power}").parse().ok()?, to))
}

/// A single number, which may be less than zero or have a power of ten: `-1,2E15`.
pub fn amount(text: &str, marks: Marks) -> Option<f64> {
    let text = text.trim();
    let rest = text.strip_prefix(['-', '\u{2212}']).unwrap_or(text);
    let (digits, power) = rest.split_once(['e', 'E']).unwrap_or((rest, "0"));
    let v: f64 = format!("{}e{}", number(digits.trim(), marks)?, power.parse::<i32>().ok()?).parse().ok()?;
    v.is_finite().then_some(if rest.len() < text.len() { -v } else { v })
}

/// Both `1.250,5` and `1,250.5` are read. Where one mark alone could mean either, the user's own way decides.
pub fn number(s: &str, marks: Marks) -> Option<f64> {
    let (points, commas) = (s.matches('.').count(), s.matches(',').count());
    let decimal = match (points, commas) {
        (0, 0) => None,
        (1, 0) | (0, 1) => {
            let mark = if points == 1 { '.' } else { ',' };
            (mark != marks.thousands || !in_groups(s, mark)).then_some(mark)
        }
        (_, 0) | (0, _) => None,
        _ => s.chars().rev().find(|c| !c.is_ascii_digit()),
    };
    let (whole, part) = decimal.map_or((s, ""), |d| s.rsplit_once(d).unwrap_or((s, "")));
    if !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let groups = |mark: char| matches!(mark, '.' | ',' | '\'' | '\u{2019}') || mark.is_whitespace();
    if let Some(mark) = whole.chars().find(|c| !c.is_ascii_digit())
        && (Some(mark) == decimal || !groups(mark) || !in_groups(whole, mark))
    {
        return None;
    }
    let digits: String = whole.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() && part.is_empty() {
        return None;
    }
    format!("0{digits}.{part}0").parse().ok()
}

/// `1.250.000`: the first group has one to three digits, the others exactly three.
fn in_groups(s: &str, mark: char) -> bool {
    let mut groups = s.split(mark);
    let first = groups.next().unwrap_or("");
    (1..=3).contains(&first.len()) && !first.starts_with('0') && groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    /// Operations done; a number on its own is not a sum.
    steps: usize,
}

impl Parser<'_> {
    fn sign(&self) -> Option<char> {
        match self.tokens.get(self.at) {
            Some(Token::Sign(c)) => Some(*c),
            _ => None,
        }
    }

    fn take(&mut self, wanted: &[char]) -> Option<char> {
        let c = self.sign().filter(|c| wanted.contains(c))?;
        self.at += 1;
        Some(c)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut left = self.product()?.0;
        while let Some(op) = self.take(&['+', '-']) {
            self.steps += 1;
            let (right, percent) = self.product()?;
            // `200+15%` adds 15% of 200.
            let right = if percent { left * right } else { right };
            let sum = if op == '+' { left + right } else { left - right };
            // What is left of `0.1+0.2-0.3` is only rounding. Whole numbers are not rounded.
            let rounded = left.fract() != 0.0 || right.fract() != 0.0;
            left = if rounded && sum.abs() < 1e-14 * left.abs().max(right.abs()) { 0.0 } else { sum };
        }
        Some(left)
    }

    /// Also tells whether it is a bare percentage.
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut left, mut percent) = self.signed()?;
        while let Some(op) = self.take(&['*', '/']) {
            self.steps += 1;
            let right = self.signed()?.0;
            left = if op == '*' { left * right } else { left / right };
            percent = false;
        }
        Some((left, percent))
    }

    fn signed(&mut self) -> Option<(f64, bool)> {
        match self.take(&['+', '-']) {
            Some('-') => self.signed().map(|(v, percent)| (-v, percent)),
            Some(_) => self.signed(),
            None => self.power(),
        }
    }

    fn power(&mut self) -> Option<(f64, bool)> {
        // `%15`, as it is written in Turkish.
        if self.take(&['%']).is_some() {
            return Some((self.value()? / 100.0, true));
        }
        let base = self.value()?;
        if self.take(&['^']).is_some() {
            self.steps += 1;
            return Some((base.powf(self.signed()?.0), false));
        }
        if self.take(&['%']).is_some() {
            return Some((base / 100.0, true));
        }
        Some((base, false))
    }

    fn value(&mut self) -> Option<f64> {
        if self.take(&['√']).is_some() {
            self.steps += 1;
            return self.value().map(f64::sqrt);
        }
        if self.take(&['(']).is_some() {
            let inside = self.sum()?;
            // The last brackets may still be open while typing.
            return (self.take(&[')']).is_some() || self.at == self.tokens.len()).then_some(inside);
        }
        let Some(Token::Number(n)) = self.tokens.get(self.at) else { return None };
        self.at += 1;
        Some(*n)
    }
}

pub fn write(v: f64, marks: Marks) -> String {
    let size = v.abs();
    let text = if size != 0.0 && !(1e-4..1e15).contains(&size) {
        let text = format!("{v:.9e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        format!("{}E{power}", short(digits))
    } else {
        let whole = if size < 1.0 { 1 } else { size.log10() as i32 + 1 };
        short(&format!("{v:.*}", (DIGITS - whole).clamp(0, 10) as usize)).to_string()
    };
    let text = if text == "-0" { "0".into() } else { text };
    text.replace('.', &marks.decimal.to_string())
}

/// Without the zeros at the end of the decimals.
fn short(s: &str) -> &str {
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { s }
}

pub fn grouped(plain: &str, marks: Marks) -> String {
    let start = plain.starts_with('-') as usize;
    let end = plain[start..].find(|c: char| !c.is_ascii_digit()).map_or(plain.len(), |n| start + n);
    let mut out = plain[..start].to_string();
    for (i, c) in plain[start..end].chars().enumerate() {
        if i > 0 && (end - start - i).is_multiple_of(3) {
            out.push(marks.thousands);
        }
        out.push(c);
    }
    out + &plain[end..]
}

fn spell(tokens: &[Token], marks: Marks) -> String {
    let mut out = String::new();
    // After a value a sign joins two numbers; elsewhere it belongs to the next one.
    let mut after_value = false;
    for (i, t) in tokens.iter().enumerate() {
        match t {
            Token::Number(n) => out += &grouped(&write(*n, marks), marks),
            Token::Sign(c @ ('+' | '-' | '*' | '/')) if after_value => {
                out.push(' ');
                out.push(match c {
                    '*' => '×',
                    '/' => '÷',
                    '-' => '\u{2212}',
                    c => *c,
                });
                out.push(' ');
            }
            Token::Sign(c) => out.push(*c),
        }
        let percent_after = *t == Token::Sign('%') && i > 0 && after_value;
        after_value = matches!(t, Token::Number(_) | Token::Sign(')')) || percent_after;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(text: &str) -> Option<String> {
        answer(text, COMMA).map(|a| a.shown)
    }

    #[test]
    fn sums_are_worked_out_in_the_right_order() {
        for (text, result) in [
            ("125*8", "1.000"),
            ("125 x 8 =", "1.000"),
            ("2+3*4", "14"),
            ("(2+3)*4", "20"),
            ("(2+3", "5"),
            ("10-4-3", "3"),
            ("100/8/2", "6,25"),
            ("2^10", "1.024"),
            ("2^3^2", "512"),
            ("-2^2+1", "-3"),
            ("2^-1", "0,5"),
            ("5*-3", "-15"),
            ("7÷2", "3,5"),
            ("5-5", "0"),
            ("0*-5", "0"),
            ("√16", "4"),
            ("√(9+16)*2", "10"),
            ("√9^2", "9"),
            ("123456789012346-123456789012345", "1"),
            ("1,5E3+1", "1.501"),
            ("2E-2*100", "2"),
        ] {
            assert_eq!(tr(text).as_deref(), Some(result), "{text}");
        }
    }

    #[test]
    fn percentages_work_like_on_a_pocket_calculator() {
        for (text, result) in [("200*15%", "30"), ("%15*200", "30"), ("200+15%", "230"), ("200-%20", "160"), ("100+%18+10", "128"), ("100+50%*2", "101"), ("50%*50%", "0,25")] {
            assert_eq!(tr(text).as_deref(), Some(result), "{text}");
        }
    }

    #[test]
    fn numbers_are_read_the_way_they_are_written() {
        for (text, comma, point) in [
            ("1.250,5*2", "2.501", "2,501"),
            ("1,250.5*2", "2.501", "2,501"),
            ("1.250*2", "2.500", "2.5"),
            ("1,250*2", "2,5", "2,500"),
            ("0.125*2", "0,25", "0.25"),
            ("3.14*2", "6,28", "6.28"),
            ("3,14*2", "6,28", "6.28"),
            (",5+1", "1,5", "1.5"),
            ("1.000.000/4", "250.000", "250,000"),
        ] {
            assert_eq!(answer(text, COMMA).unwrap().shown, comma, "{text}");
            assert_eq!(answer(text, POINT).unwrap().shown, point, "{text}");
        }
    }

    #[test]
    fn rounding_leftovers_do_not_show() {
        for (text, result) in [("0,1+0,2", "0,3"), ("0,1+0,2-0,3", "0"), ("0,1*3*10-3", "0"), ("100,1-100", "0,1"), ("1,1*1,1", "1,21"), ("1/3", "0,3333333333"), ("1/3*3", "1"), ("999999999999*9", "8.999.999.999.991")] {
            assert_eq!(tr(text).as_deref(), Some(result), "{text}");
        }
        assert_eq!(tr("10^20").as_deref(), Some("1E20"));
        assert_eq!(tr("1/80000").as_deref(), Some("1,25E-5"));
    }

    #[test]
    fn other_searches_are_left_alone() {
        for text in [
            "", "not", "2026", "-5", "%18", "(5)", "125*", "*5", "5/0", "0/0", "(0-8)^0,5", "10^999", "7-zip", "c++", "3 5", "2+3)", "()", "5+()", "√", "√-4", "2E", "2E+", "1E999*1", "1.2.3+1", "1,2,3.4+1", ".+1", "50%3", "22/12/2026", "2026-12-22", "22.12.2026", "wifi",
        ] {
            assert_eq!(answer(text, COMMA), None, "{text}");
        }
        assert_eq!(answer(&"(".repeat(9999), COMMA), None);
        // A year from a year is a sum, though.
        assert_eq!(tr("2026-1990").as_deref(), Some("36"));
    }

    #[test]
    fn going_on_from_a_result_does_not_lose_digits() {
        let third = answer("1/3", COMMA).unwrap();
        let next = format!("{}*3", third.plain);
        assert_eq!((answer(&next, COMMA).unwrap().shown.as_str(), total(&next, COMMA, Some(third.value)).unwrap().shown.as_str()), ("0,9999999999", "1"));
        assert_eq!(total(&next, COMMA, Some(third.value)).unwrap().sum, "0,3333333333 × 3");
    }

    #[test]
    fn a_number_alone_has_a_result_in_the_calculator() {
        for (text, result) in [("5", "5"), ("-5 =", "-5"), ("50%", "0,5"), ("(1.250)", "1.250"), ("22/12/2026", "0,0009049029")] {
            assert_eq!(total(text, COMMA, None).map(|a| a.shown).as_deref(), Some(result), "{text}");
        }
        for text in ["", "=", "5+", "5/0", "22.12.2026"] {
            assert_eq!(total(text, COMMA, None), None, "{text}");
        }
    }

    #[test]
    fn single_numbers_are_read_in_every_form() {
        for (text, v) in [("1.250,5", 1250.5), ("-1,2E15", -1.2e15), ("\u{2212}40", -40.0), ("1,2345e-5", 1.2345e-5), ("2E+3", 2000.0), ("1 250,5", 1250.5), (" 7 ", 7.0)] {
            assert_eq!(amount(text, COMMA), Some(v), "{text}");
        }
        for text in ["", "-", "yazı", "2*3", "1E", "1E999", "1E5E5", "--5", "3 5", "1x250", "2*300", "1/250", "1-250", "1:250"] {
            assert_eq!(amount(text, COMMA), None, "{text}");
        }
        assert_eq!((number("1,2345E-5", COMMA), number("1E500", COMMA)), (None, None));
    }

    #[test]
    fn the_result_is_copied_without_thousands_marks() {
        let a = answer("1250,5*-1000+%5", COMMA).unwrap();
        assert_eq!((a.sum.as_str(), a.shown.as_str(), a.plain.as_str()), ("1.250,5 × -1.000 + %5", "-1.313.025", "-1313025"));
        assert_eq!(answer("(8-2)/4%", POINT).unwrap().sum, "(8 \u{2212} 2) ÷ 4%");
    }
}
