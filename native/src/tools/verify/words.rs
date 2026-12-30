//! How much of the text of the drawing the page of the app shows. The share of pixels says little
//! about a page that lacks its content: most of a design is background, so a list without a single
//! row differs by one or two percent. Real data has other words than a drawing, so this is a hint
//! to look, never a verdict.

use std::collections::BTreeSet;

use crate::tools::tracking::plain;

/// Below this many different words in the drawing only a page without any text is told.
const FEW_WORDS: usize = 8;
/// The share of the drawing's words, and of its amount of text, below which a page is told.
const WORDS: f64 = 0.4;
const AMOUNT: f64 = 0.5;
/// How many texts of the drawing are named, and how much of each.
const NAMED: usize = 5;
const NAMED_LENGTH: usize = 40;

/// What a page of the app lacks. It holds no text of the app: that can be somebody's data.
#[derive(Debug, Clone, PartialEq)]
pub struct Lack {
    /// The page has no text at all that could be read.
    pub empty: bool,
    /// The share of the drawing's different words that the page shows, 0 to 1.
    pub words: f64,
    /// Texts of the drawing of which the page shows no word, the first few.
    pub missing: Vec<String>,
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().any(char::is_alphabetic))
        .map(str::to_lowercase)
}

/// Compare the texts of the drawing with those of the app; `None` when the page shows enough.
pub fn lack(drawing: &[String], app: &[String]) -> Option<Lack> {
    let all = |texts: &[String]| -> BTreeSet<String> {
        texts.iter().flat_map(|text| words(text)).collect()
    };
    let amount = |texts: &[String]| {
        let letters = texts.iter().flat_map(|text| text.chars());
        letters.filter(|c| c.is_alphanumeric()).count()
    };
    let (drawn, shown) = (all(drawing), all(app));
    if drawn.is_empty() {
        return None;
    }
    let empty = amount(app) == 0;
    let words_shown = drawn.intersection(&shown).count() as f64 / drawn.len() as f64;
    let amount_shown = amount(app) as f64 / amount(drawing) as f64;
    let little = drawn.len() >= FEW_WORDS && (words_shown < WORDS || amount_shown < AMOUNT);
    if !empty && !little {
        return None;
    }
    let mut missing: Vec<String> = Vec::new();
    for text in drawing {
        let mut own = words(text).peekable();
        if own.peek().is_none() || own.any(|word| shown.contains(&word)) {
            continue;
        }
        let seen = text.chars().filter(|c| plain(&c.to_string()));
        let text: String = seen.take(NAMED_LENGTH).collect();
        if missing.len() < NAMED && !missing.contains(&text) {
            missing.push(text);
        }
    }
    Some(Lack {
        empty,
        words: words_shown,
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(all: &[&str]) -> Vec<String> {
        all.iter().map(|text| text.to_string()).collect()
    }

    const TITLE: &str = "Orders of today";
    const ROWS: [&str; 6] = [
        "Blue vase",
        "Reserved by Ann Lee",
        "Picked up",
        "Tea bowl",
        "Reserved by Tom Hill",
        "Cancel",
    ];

    fn drawing() -> Vec<String> {
        [&[TITLE][..], &ROWS]
            .concat()
            .iter()
            .map(|t| t.to_string())
            .collect()
    }

    #[test]
    fn a_list_without_its_rows_is_told_and_other_data_is_not() {
        let lacks = lack(&drawing(), &texts(&[TITLE])).unwrap();
        assert!(!lacks.empty && lacks.words < 0.3, "{lacks:?}");
        assert_eq!(lacks.missing[..2], ["Blue vase", "Reserved by Ann Lee"]);
        let real = [
            "Orders of today",
            "Green plate",
            "Reserved by Minh Tran",
            "Picked up",
            "Cancel",
        ];
        assert_eq!(lack(&drawing(), &texts(&real)), None);
        assert_eq!(lack(&drawing(), &drawing()), None);
    }

    #[test]
    fn a_page_without_text_is_told_even_for_a_short_drawing() {
        const SIGN_IN: &str = "Sign in";
        let short = texts(&[SIGN_IN]);
        let lacks = lack(&short, &texts(&["…"])).unwrap();
        assert!(lacks.empty && lacks.missing == [SIGN_IN]);
        assert_eq!(
            lack(&short, &texts(&["Log on"])),
            None,
            "too little to tell"
        );
        assert_eq!(
            lack(&texts(&["12", "-"]), &[]),
            None,
            "a drawing without words"
        );
    }

    #[test]
    fn as_much_text_with_other_words_is_told() {
        let other =
            texts(&["an unexpected page with a lot of text that nobody has ever drawn here"]);
        let lacks = lack(&drawing(), &other).unwrap();
        assert!(!lacks.empty && lacks.missing.len() == NAMED);
        let long = "wort ".repeat(30);
        let mut own = drawing();
        own.push(long.replace("wort", "\u{202e}wort"));
        let named = lack(&own, &[]).unwrap().missing;
        let good = |text: &String| plain(text) && text.chars().count() <= NAMED_LENGTH;
        assert!(named.iter().all(good), "{named:?}");
    }
}
