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
/// text and formatting once parsed as a save sends them
/// ([`set_suggested_draft_message`](crate::telegram::requests::set_suggested_draft_message)),
/// then cleaned as TDLib cleans a draft's text (`clean_input_string`:
/// control characters such as a tab become spaces; `\r`, U+2028–U+202E,
/// U+030A, U+0333 and U+033F go) and with trailing whitespace cut,
/// formatting ending where the text now ends. A draft that comes back
/// from TDLib or the server in another spelling of what the composer
/// shows (`_a_` as `*a*`, `a ` as `a`, `**a **` as `**a**`) says the same.
pub fn same_draft_message(a: &str, b: &str) -> bool {
    a == b || sent_message(a) == sent_message(b)
}

/// One entity of [`sent_message`]: UTF-16 bounds into its text, the
/// units TDLib counts in.
#[derive(PartialEq, Eq)]
struct SentEntity {
    offset: i32,
    end: i32,
    kind: super::FormatKind,
    url: String,
    language: String,
}

/// The message `markup` makes once TDLib has the save: parsed first (the
/// parser drops its own boundary marks), then cleaned and cut, with each
/// entity moved onto the cleaned text in the same pass.
fn sent_message(markup: &str) -> (String, Vec<SentEntity>) {
    let (parsed, entities) = super::parse_format_markup(markup);
    let mut text = String::with_capacity(parsed.len());
    // `moved[i]`: where UTF-16 offset `i` of `parsed` lands in `text`.
    let mut moved = Vec::with_capacity(parsed.len() + 1);
    let mut out16 = 0i32;
    for c in parsed.chars() {
        let kept = match c {
            '\r' | '\u{2028}'..='\u{202E}' | '\u{030A}' | '\u{0333}' | '\u{033F}' => None,
            '\n' => Some('\n'),
            c if c < ' ' => Some(' '),
            c => Some(c),
        };
        moved.extend(std::iter::repeat_n(out16, c.len_utf16()));
        if let Some(kept) = kept {
            text.push(kept);
            out16 += kept.len_utf16() as i32;
        }
    }
    moved.push(out16);
    text.truncate(text.trim_end().len());
    let end16 = text.encode_utf16().count() as i32;
    let at = |offset: i32| {
        usize::try_from(offset)
            .ok()
            .and_then(|i| moved.get(i).copied())
            .unwrap_or(out16)
            .min(end16)
    };
    let entities = entities
        .into_iter()
        .filter_map(|entity| {
            let offset = at(entity.offset);
            let end = at(entity.offset.saturating_add(entity.length));
            (end > offset).then_some(SentEntity {
                offset,
                end,
                kind: entity.kind,
                url: entity.url,
                language: entity.language,
            })
        })
        .collect();
    (text, entities)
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

    #[test]
    fn the_markups_own_boundary_marks_are_not_text() {
        // A barrier between a word and a span is no space.
        assert!(!same_draft_message("foo\u{10}**bar**", "foo **bar**"));
        assert!(same_draft_message("foo\u{10}**bar**", "foo\u{10}**bar** "));
        assert!(!same_draft_message("foo\u{10}**bar**", "foo bar"));
        // An escaped marker is the marker itself, with no space after it.
        assert!(same_draft_message("\u{11}*a\u{11}*", "\u{11}*a\u{11}* "));
        assert!(!same_draft_message("\u{11}*a\u{11}*", " *a *"));
        assert!(!same_draft_message("\u{11}*a\u{11}*", "*a*"));
        assert!(same_draft_message("\u{11}> hi", "\u{11}> hi "));
        assert!(!same_draft_message("\u{11}> hi", "> hi"));
        assert!(!same_draft_message("\u{11}> hi", " > hi"));
    }

    #[test]
    fn trailing_space_inside_formatting_is_cut_with_the_formatting() {
        assert!(same_draft_message("**hola **", "**hola**"));
        assert!(same_draft_message("_ñandú _", "*ñandú*"));
        assert!(same_draft_message("> hola ", "> hola"));
        // A span left with nothing but spaces goes with them.
        assert!(same_draft_message("hola ** **", "hola"));
        assert!(!same_draft_message("**hola **", "hola"));
        assert!(!same_draft_message("> hola ", "hola"));
    }
}
