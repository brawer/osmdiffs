//! Small text helpers that several address parsers share: finding
//! words with their byte offsets, the characters that separate the
//! parts of an address, and full-width digits.

/// The words of `s`, split at whitespace, with their byte offsets.
pub(super) fn words_at(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split_whitespace()
        .map(move |w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
}

/// Characters that end a word in addition to whitespace, as between
/// the parts of `Shop 5, Level 2 (Food Court)`.
pub(super) fn is_separator(c: char) -> bool {
    matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '|')
}

/// The ASCII digit of `c`, which may be a full-width digit, as in
/// Japanese, Korean and Taiwanese addresses.
pub(super) fn ascii_digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_words_at() {
        let words: Vec<_> = words_at("  Via  Roma 3").collect();
        assert_eq!(words, vec![(2, "Via"), (7, "Roma"), (12, "3")]);
        let words: Vec<_> = words_at("ул. Ленина").collect();
        assert_eq!(words, vec![(0, "ул."), (6, "Ленина")]);
        assert_eq!(words_at(" ").count(), 0);
    }

    #[test]
    fn test_is_separator() {
        assert!(is_separator(','));
        assert!(is_separator('|'));
        assert!(!is_separator('-'));
        assert!(!is_separator(' '));
    }

    #[test]
    fn test_ascii_digit() {
        assert_eq!(ascii_digit('7'), Some('7'));
        assert_eq!(ascii_digit('０'), Some('0'));
        assert_eq!(ascii_digit('９'), Some('9'));
        assert_eq!(ascii_digit('a'), None);
        assert_eq!(ascii_digit('四'), None);
    }
}
