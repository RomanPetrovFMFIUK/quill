//! What a composer draft save carries.
use crate::rich::RichDraft;

/// The composer's content for a draft slot: message markup from the
/// field, or a rich draft shown in place of the field (tdesktop keeps a
/// cloud draft with either `textWithTags` or `richMessage`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftContent {
    Text(String),
    Rich(RichDraft),
}

impl DraftContent {
    /// The content worth saving, or `None` to clear the slot: blank text
    /// clears it unless `keeps_draft` (a reply or post terms still make a
    /// draft).
    pub fn to_store(self, keeps_draft: bool) -> Option<Self> {
        match self {
            Self::Text(text) => super::draft_text_to_store(&text, keeps_draft)
                .is_some()
                .then_some(Self::Text(text)),
            rich @ Self::Rich(_) => Some(rich),
        }
    }

    /// The text a [`ChatDraft`](crate::telegram::envelope::ChatDraft)
    /// stores: empty for a rich draft.
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Rich(_) => "",
        }
    }

    pub fn rich(&self) -> Option<&RichDraft> {
        match self {
            Self::Text(_) => None,
            Self::Rich(rich) => Some(rich),
        }
    }
}

/// Whether two pieces of composer markup make the same message: the same
/// text and formatting once TDLib has cleaned the text
/// (`clean_input_string`: control characters such as a tab become spaces;
/// `\r`, U+2028–U+202E, U+030A, U+0333 and U+033F go) and with trailing
/// whitespace cut, as a sent message has it. A draft that comes back from
/// TDLib or the server in another spelling of what the composer shows
/// (`_a_` as `*a*`, `a ` as `a`) says the same.
pub fn same_draft_message(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (text_a, entities_a) = super::parse_format_markup(&tdlib_clean(a));
    let (text_b, entities_b) = super::parse_format_markup(&tdlib_clean(b));
    text_a.trim_end() == text_b.trim_end() && entities_a == entities_b
}

/// TDLib `clean_input_string` on composer text.
fn tdlib_clean(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\r' | '\u{2028}'..='\u{202E}' | '\u{030A}' | '\u{0333}' | '\u{033F}' => None,
            '\n' => Some('\n'),
            c if c < ' ' => Some(' '),
            c => Some(c),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::same_draft_message;

    #[test]
    fn a_draft_in_another_spelling_of_the_same_message_is_the_same() {
        // The server cuts trailing spaces; TDLib turns a tab into a space
        // and drops `\r`; `_a_` comes back as `*a*`.
        assert!(same_draft_message("este es le bug  ", "este es le bug"));
        assert!(same_draft_message("hola\tmundo", "hola mundo"));
        assert!(same_draft_message("a\r\nb", "a\nb"));
        assert!(same_draft_message("¿sí? _ñandú_ ", "¿sí? *ñandú*"));
    }

    #[test]
    fn a_draft_that_says_something_else_is_not_the_same() {
        assert!(!same_draft_message("hola mundo", "hola"));
        assert!(!same_draft_message(" hola", "hola"));
        assert!(!same_draft_message("**hola**", "hola"));
        assert!(!same_draft_message("hola\n", "hola\nmundo"));
    }
}
