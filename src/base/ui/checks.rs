//! Lines with a box to tick. In the text the box is one letter, so notes read well in any other program too.

pub const OPEN: char = '☐';
pub const DONE: char = '☑';
/// Bytes of a box and the gap after it.
pub const LEN: usize = OPEN.len_utf8() + 1;

/// The box at the start of a line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Check {
    /// Bytes of the blanks before it.
    pub indent: usize,
    pub done: bool,
}

pub fn of(line: &str) -> Option<Check> {
    let body = line.trim_start_matches([' ', '\t']);
    let done = body.starts_with(DONE);
    (body.starts_with([OPEN, DONE]) && body[OPEN.len_utf8()..].starts_with(' ')).then_some(Check { indent: line.len() - body.len(), done })
}

/// The box meant by what has been typed on a line so far, and the bytes of the blanks before it.
pub fn typed(line: &str) -> Option<(usize, char)> {
    let body = line.trim_start_matches([' ', '\t']);
    let mark = match body {
        "[] " | "[ ] " => OPEN,
        "[x] " | "[X] " => DONE,
        _ => return None,
    };
    Some((line.len() - body.len(), mark))
}

/// The line without its box.
pub fn bare(line: &str) -> &str {
    of(line).map_or(line, |c| &line[c.indent + LEN..])
}

/// These lines with a box each, or without if all had one. Blank lines between others stay as they are.
pub fn turned(lines: &str) -> String {
    let all: Vec<&str> = lines.split('\n').collect();
    let full = |l: &&&str| !l.trim().is_empty();
    let off = all.iter().any(|l| full(&l)) && all.iter().filter(full).all(|l| of(l).is_some());
    let new = |l: &&str| {
        let indent = l.len() - l.trim_start_matches([' ', '\t']).len();
        match of(l) {
            Some(_) if off => format!("{}{}", &l[..indent], bare(l)),
            None if !off && (all.len() == 1 || !l.trim().is_empty()) => format!("{}{OPEN} {}", &l[..indent], &l[indent..]),
            _ => l.to_string(),
        }
    };
    all.iter().map(new).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_needs_its_gap_and_the_start_of_the_line() {
        assert_eq!((of("☐ süt"), of("\t☑ "), of("☐süt"), of("a ☐ b"), of("")), (Some(Check { indent: 0, done: false }), Some(Check { indent: 1, done: true }), None, None, None));
        assert_eq!((typed("  [] "), typed("[x] "), typed("a [] "), typed("[]")), (Some((2, OPEN)), Some((0, DONE)), None, None));
        assert_eq!((bare("  ☑ çay"), bare(" çay")), ("çay", " çay"));
    }

    #[test]
    fn turning_twice_gives_the_same_lines() {
        for lines in ["bir\n\n  iki", "", "tek"] {
            assert_eq!(turned(&turned(lines)), lines);
        }
        // With only some ticked nothing is lost: the rest get theirs.
        assert_eq!(turned("☑ bir\niki"), "☑ bir\n☐ iki");
    }
}