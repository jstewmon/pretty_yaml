//! Decode scalar values and check whether changing their style is safe.

use yaml_parser::{SyntaxKind, SyntaxToken};

/// Accept plain text only when both YAML 1.1 and YAML 1.2 Core treat it
/// as a string. Reject a superset of numeric and timestamp spellings:
/// false negatives leave the author's scalar style intact.
fn resolves_to_string(text: &str) -> bool {
    if matches!(text, "" | "~" | "<<" | "=")
        || ["null", "true", "false", "yes", "no", "on", "off", "y", "n"]
            .iter()
            .any(|word| text.eq_ignore_ascii_case(word))
    {
        return false;
    }

    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned.eq_ignore_ascii_case(".inf") || unsigned.eq_ignore_ascii_case(".nan") {
        return false;
    }
    // Some YAML 1.1 readers accept an exponent without a mantissa.
    if let Some(exponent) = unsigned.strip_prefix(['e', 'E']) {
        let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        return digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit());
    }
    if !unsigned.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return true;
    }

    // YAML 1.1 timestamps can include spaces before the time and zone.
    let bytes = unsigned.as_bytes();
    if bytes.get(4) == Some(&b'-')
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes.iter().all(|b| {
            matches!(
                b,
                b'0'..=b'9' | b'-' | b'+' | b':' | b'.' | b'T' | b't' | b'Z' | b'z' | b' ' | b'\t'
            )
        })
    {
        return false;
    }
    // Binary, octal and hexadecimal. Legacy leading-zero octal is
    // covered by the decimal check below.
    if let Some(rest) = unsigned.strip_prefix('0')
        && rest.starts_with(['b', 'B', 'o', 'O', 'x', 'X'])
        && rest[1..]
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'_')
    {
        return false;
    }
    // Includes decimal, scientific and YAML 1.1 sexagesimal notation.
    !unsigned.bytes().all(|b| {
        matches!(
            b,
            b'0'..=b'9' | b'_' | b'.' | b'e' | b'E' | b'+' | b'-' | b':'
        )
    })
}

/// Type resolution alone cannot tell whether the plain spelling is legal.
/// For portability, keep leading indicators and document markers quoted.
pub(crate) fn can_render_as_plain(text: &str, in_flow: bool) -> bool {
    resolves_to_string(text)
        && text.trim() == text
        && !text.starts_with(|c| "-?:,[]{}#&*!|>'\"%@`".contains(c))
        && !text.starts_with("...")
        && !text.contains(": ")
        && !text.ends_with(':')
        && !text.contains(" #")
        // The plain scalar formatter trims Unicode whitespace at line breaks.
        && !text.contains('\u{feff}')
        && !text.chars().any(|c| c != ' ' && c.is_whitespace())
        && !(in_flow && text.contains([',', '[', ']', '{', '}']))
}

pub(super) fn scalar_value(token: &SyntaxToken) -> Option<String> {
    let raw = token.text();
    let value = match token.kind() {
        SyntaxKind::SINGLE_QUOTED_SCALAR => raw[1..raw.len() - 1].replace("''", "'"),
        SyntaxKind::DOUBLE_QUOTED_SCALAR => {
            if raw.contains('\n') && raw.contains('\\') {
                return None;
            }
            let mut chars = raw[1..raw.len() - 1].chars();
            let mut value = String::new();
            while let Some(c) = chars.next() {
                value.push(if c == '\\' {
                    match chars.next()? {
                        'n' => '\n',
                        c @ ('\\' | '"' | '/') => c,
                        _ => return None,
                    }
                } else {
                    c
                });
            }
            value
        }
        SyntaxKind::PLAIN_SCALAR if resolves_to_string(raw) => raw.to_owned(),
        _ => return None,
    };
    if !raw.contains('\n') {
        return Some(value);
    }
    // A single physical break folds to a space. Each empty line adds
    // one newline instead. Keep manually wrapped single paragraphs as-is.
    if value.ends_with([' ', '\n']) {
        return None;
    }
    let mut lines = value.lines();
    let mut result = lines.next()?.trim_end_matches(' ').to_owned();
    let mut blanks = 0;
    for line in lines {
        let line = line.trim_start_matches(' ');
        if line.is_empty() {
            blanks += 1;
        } else {
            if blanks == 0 {
                result.push(' ');
            } else {
                result.extend(std::iter::repeat_n('\n', blanks));
                blanks = 0;
            }
            result.push_str(line.trim_end_matches(' '));
        }
    }
    result.contains('\n').then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_in_either_schema() {
        for text in [
            "",
            "~",
            "NULL",
            "True",
            "false",
            "YES",
            "Off",
            "n",
            "Y",
            "on",
            "No",
            "0",
            "-012",
            "+12_345",
            "0b101",
            "0o77",
            "-0xFA_CE",
            "1:20:30",
            "1:20.5",
            "1.",
            "-.5",
            "+1e3",
            "e34",
            "-E-2",
            "+e3",
            "2.1E-5",
            ".NaN",
            "-.Inf",
            "2026-01-02",
            "2001-12-15 02:59:43.1 Z",
            "2001-1-2t1:22:30-05:00",
            "<<",
            "=",
        ] {
            assert!(!resolves_to_string(text), "{text:?}");
        }
        for text in [
            "100 years ago",
            "2fast",
            "2026-01-02 release",
            "yes please",
            "nullify",
            "example",
            "λ",
        ] {
            assert!(resolves_to_string(text), "{text:?}");
        }
    }

    #[test]
    fn plain_syntax_depends_on_context() {
        for text in [
            "",
            " ",
            " leading",
            "trailing ",
            "a: b",
            "a:",
            "a #b",
            "one \u{a0}two",
            "---",
            "...",
            "*ref",
            "#note",
            "!type",
            "a\nb",
            "yes",
        ] {
            assert!(!can_render_as_plain(text, false), "{text:?}");
        }
        assert!(can_render_as_plain("one, two", false));
        assert!(!can_render_as_plain("one, two", true));
        assert!(can_render_as_plain("https://example.org", false));
    }
}
