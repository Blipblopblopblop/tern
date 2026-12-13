//! Makes network-supplied strings safe to print on a terminal.

const MAX_CHARS: usize = 120;

/// Replaces control and text-direction characters, and caps the length.
pub fn clean(s: &str) -> String {
    s.chars()
        .take(MAX_CHARS)
        .map(|c| match c {
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '?',
            c if c.is_control() => '?',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_escapes_and_direction_overrides() {
        assert_eq!(clean("a\x1b]0;x\x07b"), "a?]0;x?b");
        assert_eq!(clean("cod\u{202e}gpj.exe"), "cod?gpj.exe");
        assert_eq!(clean("Ali's iPhone 📱"), "Ali's iPhone 📱");
        assert_eq!(clean(&"x".repeat(500)).len(), MAX_CHARS);
    }
}
