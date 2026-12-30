//! Letters as they are seen: an emoji, a flag or a letter with its accent may be made of several characters, yet it is
//! passed over and deleted as one.

const JOINER: char = '\u{200D}';

/// Sits on the letter before it: accents, shades of skin, forms of emoji.
fn leans(c: char) -> bool {
    matches!(c, JOINER | '\u{300}'..='\u{36F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}')
}

/// Two of these make a flag.
fn half_flag(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// Where the letter ending at `at` begins.
pub fn before(text: &str, at: usize) -> usize {
    let mut back = text[..at].char_indices().rev();
    let Some((mut start, mut c)) = back.next() else { return 0 };
    if half_flag(c) {
        let others = text[..start].chars().rev().take_while(|c| half_flag(*c)).count();
        return if others % 2 == 1 { start - c.len_utf8() } else { start };
    }
    for (i, p) in back {
        if p == '\n' || !(leans(c) || p == JOINER) {
            break;
        }
        (start, c) = (i, p);
    }
    start
}

/// Where the letter beginning at `at` ends.
pub fn after(text: &str, at: usize) -> usize {
    let mut rest = text[at..].chars();
    let Some(first) = rest.next() else { return at };
    let (mut end, mut last) = (at + first.len_utf8(), first);
    if first == '\n' {
        return end;
    }
    for c in rest {
        let flag = half_flag(first) && half_flag(c) && end == at + first.len_utf8();
        if !flag && !leans(c) && last != JOINER {
            break;
        }
        (end, last) = (end + c.len_utf8(), c);
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_is_passed_over_whole() {
        // A family, a flag, a hand with a shade of skin, a heart in colour, a letter with an accent of its own.
        for one in ["a", "ş", "🎂", "👨\u{200D}👩\u{200D}👧", "🇹🇷", "👍🏽", "❤\u{FE0F}", "e\u{301}", "\n"] {
            let text = format!("x{one}y");
            assert_eq!((after(&text, 1), before(&text, 1 + one.len())), (1 + one.len(), 1), "{one:?}");
        }
        let flags = "🇹🇷🇩🇪";
        assert_eq!((after(flags, 0), before(flags, flags.len())), (8, 8));
        assert_eq!((before("", 0), after("", 0), before("\n\u{301}", 3), after("\n\u{301}", 0)), (0, 0, 1, 1));
    }
}