//! How the lines of a text file end. In a file that mixes several ways each line keeps its own.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ends {
    Windows,
    Unix,
    OldMac,
}

impl Ends {
    pub fn text(self) -> &'static str {
        match self {
            Ends::Windows => "\r\n",
            Ends::Unix => "\n",
            Ends::OldMac => "\r",
        }
    }
}

/// The end of every line, in order.
fn each(text: &str) -> Vec<Ends> {
    let b = text.as_bytes();
    let end = |i: usize| match b[i] {
        b'\n' if i > 0 && b[i - 1] == b'\r' => Some(Ends::Windows),
        b'\n' => Some(Ends::Unix),
        b'\r' if b.get(i + 1) != Some(&b'\n') => Some(Ends::OldMac),
        _ => None,
    };
    (0..b.len()).filter_map(end).collect()
}

/// A text as it was read or written last, and the end of each of its lines.
#[derive(Clone, PartialEq, Debug)]
pub struct Mixed {
    text: String,
    ends: Vec<Ends>,
}

/// The text with plain line ends, the way most of its lines end (`usual` if it has a single line) and, if they do not all
/// end the same way, the end of each.
pub fn plain(text: &str, usual: Ends) -> (String, Ends, Option<Mixed>) {
    let ends = each(text);
    let of = |e: Ends| ends.iter().filter(|x| **x == e).count();
    let most = [Ends::Windows, Ends::Unix, Ends::OldMac].into_iter().rev().max_by_key(|e| of(*e)).filter(|_| !ends.is_empty()).unwrap_or(usual);
    let mixed = of(most) < ends.len();
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mixed = mixed.then(|| Mixed { text: text.clone(), ends });
    (text, most, mixed)
}

/// Puts the ends back. Lines that were there before keep theirs, new ones get the `usual`.
pub fn with_ends(text: &str, usual: Ends, was: Option<&Mixed>) -> (String, Option<Mixed>) {
    let Some(was) = was else { return (text.replace('\n', usual.text()), None) };
    let (old, new): (Vec<&str>, Vec<&str>) = (was.text.split('\n').collect(), text.split('\n').collect());
    let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let last = old.iter().rev().zip(new.iter().rev()).take(old.len().min(new.len()) - first).take_while(|(a, b)| a == b).count();
    let end = |i: usize| {
        let before = if i >= new.len() - last { Some(i + old.len() - new.len()) } else { Some(i).filter(|i| *i < old.len() - last) };
        before.and_then(|i| was.ends.get(i)).copied().unwrap_or(usual)
    };
    let ends: Vec<Ends> = (0..new.len() - 1).map(end).collect();
    let mut all = String::with_capacity(text.len() + ends.len());
    for (i, line) in new.iter().enumerate() {
        all.push_str(line);
        all.push_str(ends.get(i).map_or("", |e| e.text()));
    }
    (all, Some(Mixed { text: text.into(), ends }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_keeps_its_own_end() {
        let (text, most, was) = plain("a\r\nb\nc\r\nd\re\r\n", Ends::Unix);
        assert_eq!((text.as_str(), most), ("a\nb\nc\nd\ne\n", Ends::Windows));
        let write = |new: &str, was: &Option<Mixed>| with_ends(new, most, was.as_ref());
        assert_eq!(write(&text, &was).0, "a\r\nb\nc\r\nd\re\r\n");
        // Changed inside a line, a line more, a line less.
        assert_eq!(write("a\nB!\nc\nd\ne\n", &was).0, "a\r\nB!\nc\r\nd\re\r\n");
        let (more, now) = write("a\nb\nnew\nc\nd\ne\n", &was);
        assert_eq!(more, "a\r\nb\nnew\r\nc\r\nd\re\r\n");
        assert_eq!(write("b\nnew\nc\nd\ne\n", &now).0, "b\nnew\r\nc\r\nd\re\r\n");
        assert_eq!((write("", &was).0.as_str(), write("a", &was).0.as_str()), ("", "a"));
    }

    #[test]
    fn most_files_have_a_single_way() {
        for (text, most) in [("a\r\nb\r\n", Ends::Windows), ("a\nb", Ends::Unix), ("a\rb\r", Ends::OldMac), ("", Ends::Windows), ("a", Ends::Windows)] {
            let (plain, found, was) = plain(text, Ends::Windows);
            assert!(found == most && was.is_none() && !plain.contains('\r'), "{text:?}");
            assert_eq!(with_ends(&plain, found, None).0, text);
        }
        // As many of each: the way of Windows.
        assert_eq!(plain("a\nb\r\n", Ends::Unix).1, Ends::Windows);
    }
}
