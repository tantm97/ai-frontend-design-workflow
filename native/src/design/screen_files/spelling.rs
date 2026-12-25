//! When two spellings name one file. A page and the disk can differ in letter case, and in
//! whether a letter with an accent is one character or a letter and its marks: macOS and the
//! programs that write names do either.

/// The marks of the tones, in the order of [`VOWELS`].
const TONES: [char; 5] = ['\u{301}', '\u{300}', '\u{309}', '\u{303}', '\u{323}'];
/// A vowel, the same in single characters without a tone, and it with each tone.
const VOWELS: [(&str, char, &str); 12] = [
    ("a", 'a', "áàảãạ"),
    ("a\u{306}", 'ă', "ắằẳẵặ"),
    ("a\u{302}", 'â', "ấầẩẫậ"),
    ("e", 'e', "éèẻẽẹ"),
    ("e\u{302}", 'ê', "ếềểễệ"),
    ("i", 'i', "íìỉĩị"),
    ("o", 'o', "óòỏõọ"),
    ("o\u{302}", 'ô', "ốồổỗộ"),
    ("o\u{31b}", 'ơ', "ớờởỡợ"),
    ("u", 'u', "úùủũụ"),
    ("u\u{31b}", 'ư', "ứừửữự"),
    ("y", 'y', "ýỳỷỹỵ"),
];

fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

/// The name in small letters, each letter with an accent as the letter and its marks, the marks
/// in one order. Whole for the letters of Vietnamese and what shares them.
pub fn folded(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut marks: Vec<char> = Vec::new();
    let flush = |out: &mut String, marks: &mut Vec<char>| {
        marks.sort_unstable();
        out.extend(marks.drain(..));
    };
    for c in name.chars().flat_map(char::to_lowercase) {
        if is_mark(c) {
            marks.push(c);
            continue;
        }
        flush(&mut out, &mut marks);
        let toned = |of: &str| of.chars().position(|t| t == c);
        let found = VOWELS.iter().find_map(|(base, plain, tones)| {
            let tone = toned(tones).and_then(|at| TONES.get(at));
            (*plain == c || tone.is_some()).then_some((*base, tone))
        });
        match found {
            Some((base, tone)) => {
                let mut letters = base.chars();
                out.extend(letters.next());
                marks.extend(letters);
                marks.extend(tone);
            }
            None => out.push(c),
        }
    }
    flush(&mut out, &mut marks);
    out
}

/// Whether [`folded`] took every accent apart, so that another folded name is another file.
pub fn is_sure(folded: &str) -> bool {
    folded
        .chars()
        .all(|c| c.is_ascii() || is_mark(c) || c == 'đ')
}

/// The name without the letters that can be written in two ways.
fn bare(folded: &str) -> String {
    let mut out = String::new();
    let mut letter = false;
    for c in folded.chars() {
        if is_mark(c) {
            if std::mem::take(&mut letter) {
                out.pop();
            }
        } else {
            letter = c.is_ascii();
            out.extend(Some(c).filter(char::is_ascii));
        }
    }
    out
}

/// Whether two folded names can be one file: they are the same, or they differ only where a
/// letter this module does not know can be written in two ways.
pub fn can_be_one(a: &str, b: &str) -> bool {
    a == b || (!(is_sure(a) && is_sure(b)) && bare(a) == bare(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composed_and_decomposed_names_are_one() {
        for (composed, apart) in [
            ("gi\u{1ecf}-h\u{e0}ng.png", "gio\u{309}-ha\u{300}ng.png"),
            ("m\u{1ead}t.png", "ma\u{323}\u{302}t.png"),
            ("n\u{1ead}t.png", "n\u{e2}\u{323}t.png"),
            ("S\u{1ef0}.png", "su\u{31b}\u{323}.png"),
            ("\u{110}\u{1ed3}.png", "\u{111}o\u{302}\u{300}.png"),
        ] {
            assert_eq!(folded(composed), folded(apart), "{composed}");
        }
        for (one, other) in [
            ("b\u{e1}n.png", "b\u{e0}n.png"),
            ("man.png", "m\u{e0}n.png"),
            ("\u{111}o.png", "do.png"),
        ] {
            assert!(!can_be_one(&folded(one), &folded(other)), "{one} {other}");
        }
    }

    /// Letters this module does not know: they may be one file, and other letters are not.
    #[test]
    fn a_letter_it_does_not_know_can_match() {
        let one = |a: &str, b: &str| can_be_one(&folded(a), &folded(b));
        assert!(one("gr\u{f6}\u{df}e.png", "gro\u{308}\u{df}e.png"));
        assert!(one("\u{d55c}.png", "\u{1112}\u{1161}\u{11ab}.png"));
        assert!(!one("t\u{f6}n.png", "ton.png"));
        assert!(!one("gr\u{f6}n.png", "gr\u{f6}m.png"));
    }
}
