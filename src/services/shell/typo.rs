//! Matching that forgives typing mistakes: a wrong, missing, extra or swapped letter.

/// How many mistakes separate the query from the name; None if they are too different. Every word of the query
/// must start some word of the name. Both must be folded.
pub fn mistakes(name: &str, query: &str) -> Option<usize> {
    let mut asked = words(query).peekable();
    asked.peek()?;
    asked.map(|q| best(name, &q.chars().collect::<Vec<_>>())).sum()
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// Short words must be typed right: forgiving them would match everything.
fn allowed(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

fn best(name: &str, q: &[char]) -> Option<usize> {
    let most = allowed(q.len());
    words(name).filter(|w| starts_alike(w, q)).map(|w| to_prefix(q, &w.chars().collect::<Vec<_>>())).min().filter(|n| *n <= most)
}

/// The first letter is rarely mistyped; it may only have swapped places with the second.
fn starts_alike(word: &str, q: &[char]) -> bool {
    let mut c = word.chars();
    let (a, b) = (c.next(), c.next());
    a == q.first().copied() || (a == q.get(1).copied() && b == q.first().copied())
}

/// Fewest edits that turn `q` into some beginning of `word`; swapping two neighbours counts as one.
fn to_prefix(q: &[char], word: &[char]) -> usize {
    let mut older = Vec::new();
    let mut above: Vec<usize> = (0..=word.len()).collect();
    for i in 1..=q.len() {
        let mut row = vec![i];
        for j in 1..=word.len() {
            let mut n = (above[j - 1] + (q[i - 1] != word[j - 1]) as usize).min(above[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && q[i - 1] == word[j - 2] && q[i - 2] == word[j - 1] {
                n = n.min(older[j - 2] + 1);
            }
            row.push(n);
        }
        older = std::mem::replace(&mut above, row);
    }
    above.into_iter().min().unwrap_or(q.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_mistake_is_forgiven() {
        // Swapped, missing, extra, wrong, first two swapped.
        for q in ["chorme", "chrme", "chrrome", "chtome", "hcrome", "chrome"] {
            assert_eq!(mistakes("google chrome", q), Some((q != "chrome") as usize), "{q}");
        }
        assert_eq!(mistakes("visual studio code", "vusual stduio"), Some(2));
        assert_eq!(mistakes("photoshop", "phottoshpo"), Some(2));
        // A mistake while still typing.
        assert_eq!(mistakes("photoshop", "phtoo"), Some(1));
    }

    #[test]
    fn different_and_short_words_do_not_match() {
        assert_eq!(mistakes("google chrome", "charlie"), None);
        assert_eq!(mistakes("notepad", "nit"), None);
        assert_eq!(mistakes("notepad", "epad"), None);
        assert_eq!(mistakes("visual studio code", "vusual paint"), None);
        assert_eq!(mistakes("notepad", "  "), None);
        assert_eq!(mistakes("", "chrome"), None);
    }
}
