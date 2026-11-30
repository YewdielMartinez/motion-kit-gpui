//! Code snippets: extraction from the `snippets/` modules and a tiny Rust highlighter.

use std::ops::Range;

/// The text of snippet `key`: the lines between `// [key]` and the next `// [/]`, dedented, taken
/// from the first snippet module that has it (see [`crate::snippets::SOURCES`]). An unknown key
/// returns an empty string (a test checks every key the pages use).
pub fn snippet(key: &str) -> String {
    let open = format!("// [{key}]");
    let mut lines = Vec::new();
    for source in crate::snippets::SOURCES {
        let mut inside = false;
        for line in source.lines() {
            let trimmed = line.trim();
            if !inside {
                inside = trimmed == open;
                continue;
            }
            if trimmed == "// [/]" {
                break;
            }
            lines.push(line.trim_end());
        }
        if inside {
            break;
        }
    }
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| if l.len() >= indent { &l[indent..] } else { "" })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Token classes painted by the code block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Keyword,
    Type,
    Str,
    Num,
    Comment,
}

const KEYWORDS: &[&str] = &[
    "let", "mut", "move", "fn", "impl", "for", "struct", "use", "as", "if", "else", "match",
    "return", "self", "Self", "true", "false", "Some", "None", "pub", "in", "dyn", "const",
];

/// Highlight ranges (byte offsets) of one line of Rust.
pub fn highlight(line: &str) -> Vec<(Range<usize>, Tok)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let ch = b[i];
        if ch == b'/' && b.get(i + 1) == Some(&b'/') {
            out.push((i..b.len(), Tok::Comment));
            break;
        }
        if ch == b'"' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push((start..i, Tok::Str));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') {
                // `0.0..` stops at the range dots.
                if b[i] == b'.' && b.get(i + 1) == Some(&b'.') {
                    break;
                }
                i += 1;
            }
            out.push((start..i, Tok::Num));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            if KEYWORDS.contains(&word) {
                out.push((start..i, Tok::Keyword));
            } else if word.as_bytes()[0].is_ascii_uppercase() {
                out.push((start..i, Tok::Type));
            }
            continue;
        }
        // Skip one char (multi-byte safe).
        i += line[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every snippet key the registry lists exists and is not empty.
    #[test]
    fn every_used_key_has_a_snippet() {
        for def in crate::pages::registry::REGISTRY {
            for key in def.snippets {
                assert!(
                    !snippet(key).trim().is_empty(),
                    "page `{}`: missing snippet `{key}`",
                    def.id
                );
            }
        }
    }

    /// A key is defined once across all modules, and every defined key is listed by some page.
    #[test]
    fn snippet_keys_are_unique_and_all_used() {
        let mut defined = Vec::new();
        for source in crate::snippets::SOURCES {
            for line in source.lines() {
                let t = line.trim();
                if let Some(key) = t.strip_prefix("// [").and_then(|r| r.strip_suffix(']'))
                    && key != "/"
                {
                    defined.push(key);
                }
            }
        }
        let mut sorted = defined.clone();
        sorted.sort_unstable();
        let total = sorted.len();
        sorted.dedup();
        assert_eq!(sorted.len(), total, "a snippet key is defined twice");
        let used: Vec<_> = crate::pages::registry::REGISTRY
            .iter()
            .flat_map(|d| d.snippets.iter().copied())
            .collect();
        for key in defined {
            assert!(
                used.contains(&key),
                "snippet `{key}` is not used by any page"
            );
        }
    }

    #[test]
    fn snippet_is_dedented_and_stops_at_the_end_marker() {
        let s = snippet("toggle");
        assert!(s.starts_with("Toggle::new"));
        assert!(!s.contains("// [/]"));
    }

    #[test]
    fn highlighter_finds_strings_types_numbers_and_comments() {
        let line = r#"let x = Button::primary("a \"b\"", 1.0); // fin"#;
        let toks: Vec<_> = highlight(line)
            .into_iter()
            .map(|(r, t)| (&line[r], t))
            .collect();
        assert_eq!(
            toks,
            vec![
                ("let", Tok::Keyword),
                ("Button", Tok::Type),
                (r#""a \"b\"""#, Tok::Str),
                ("1.0", Tok::Num),
                ("// fin", Tok::Comment),
            ]
        );
        // Ranges stop at `..`.
        let r = "0.0..1";
        assert_eq!(&r[highlight(r)[0].0.clone()], "0.0");
        // Non-ASCII text does not split a char.
        let _ = highlight("\"Tipografía\" ñ");
    }
}
