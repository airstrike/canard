//! Cleans up text from untrusted sources.

/// Put untrusted text on one line, cut it to at most `most` characters, and
/// remove invisible characters and those that change the direction of the text.
pub(crate) fn tidy(words: &str, most: usize) -> String {
    let is_odd = |letter: char| {
        letter.is_control()
            || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let words: Vec<&str> = words.split_whitespace().collect();
    let words = words.join(" ");
    words.chars().filter(|&it| !is_odd(it)).take(most).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_and_direction_marks_are_removed() {
        assert_eq!(tidy("  A\n\t b ", 10), "A b");
        assert_eq!(tidy("moc\u{202e}.live\u{200b}", 20), "moc.live");
        assert_eq!(tidy("\u{1f986}\u{1f986}\u{1f986}", 2), "\u{1f986}\u{1f986}");
    }
}
