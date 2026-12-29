use crate::{
    config::{KeyPathSegment, KeySelector, KeySort},
    printer::{Ctx, should_ignore},
};
use rowan::ast::AstNode;
use std::{cmp::Ordering, collections::HashSet, ops::Range};
use yaml_parser::{
    SyntaxElement,
    SyntaxKind::*,
    ast::{BlockMap, BlockMapEntry},
};

enum Step {
    Key(String),
    Item,
}

fn matches_path(pattern: &[KeyPathSegment], path: &[Step]) -> bool {
    // Remember the most recent ** and let it consume another step on a mismatch.
    let (mut i, mut j) = (0, 0);
    let mut wildcard = None;
    while j < path.len() {
        if matches!(pattern.get(i), Some(KeyPathSegment::Name(s)) if s == "**") {
            i += 1;
            wildcard = Some((i, j));
            continue;
        }
        let matched = match (pattern.get(i), &path[j]) {
            (Some(KeyPathSegment::Name(s)), Step::Item) => s == "[]",
            (Some(KeyPathSegment::Name(s)), Step::Key(k)) => s == "*" || (s != "[]" && s == k),
            (Some(KeyPathSegment::Literal { key }), Step::Key(k)) => key == k,
            _ => false,
        };
        if matched {
            i += 1;
            j += 1;
        } else if let Some((next, consumed)) = wildcard {
            i = next;
            j = consumed + 1;
            wildcard = Some((i, j));
        } else {
            return false;
        }
    }
    pattern[i..]
        .iter()
        .all(|p| matches!(p, KeyPathSegment::Name(s) if s == "**"))
}

fn key_name(entry: &BlockMapEntry) -> Option<String> {
    let key = entry.key()?;
    let flow = key.flow()?;
    let token = flow.syntax().first_token()?;
    let text = token.text();
    if text.contains(['\r', '\n']) || token.text_range() != flow.syntax().text_range() {
        return None;
    }
    match token.kind() {
        PLAIN_SCALAR if resolves_to_string(text) => Some(text.to_owned()),
        SINGLE_QUOTED_SCALAR => Some(
            text.strip_prefix('\'')?
                .strip_suffix('\'')?
                .replace("''", "'"),
        ),
        DOUBLE_QUOTED_SCALAR if !text.contains('\\') => {
            Some(text.strip_prefix('"')?.strip_suffix('"')?.to_owned())
        }
        _ => None,
    }
}

struct Entry {
    name: String,
    rank: usize,
    lowercase: String,
    range: Range<usize>,
}

impl Entry {
    fn compare(&self, other: &Self, sort: KeySort) -> Ordering {
        self.rank.cmp(&other.rank).then_with(|| {
            let case = || self.name.cmp(&other.name);
            match sort {
                KeySort::Preserve => Ordering::Equal,
                KeySort::CaseSensitive => case(),
                KeySort::CaseInsensitive => self.lowercase.cmp(&other.lowercase),
                KeySort::UpperFirst => self.lowercase.cmp(&other.lowercase).then_with(case),
                KeySort::LowerFirst => self
                    .lowercase
                    .cmp(&other.lowercase)
                    .then_with(|| case().reverse()),
            }
        })
    }
}

fn mapping_path(map: &BlockMap) -> Option<Vec<Step>> {
    let mut path = Vec::new();
    for node in map.syntax().ancestors() {
        match node.kind() {
            BLOCK_MAP_ENTRY => path.push(Step::Key(key_name(&BlockMapEntry::cast(node)?)?)),
            BLOCK_SEQ_ENTRY => path.push(Step::Item),
            BLOCK_MAP_KEY => return None,
            BLOCK if node.children().any(|n| n.kind() == PROPERTIES) => return None,
            _ => {}
        }
    }
    path.reverse();
    Some(path)
}

pub(super) fn ordered_children(map: &BlockMap, ctx: &Ctx) -> Option<Vec<SyntaxElement>> {
    map.entries().nth(1)?;
    let path = mapping_path(map)?;
    let rule = ctx
        .options
        .key_order
        .iter()
        .find(|rule| match &rule.selector {
            KeySelector::Key(name) => matches!(path.last(), Some(Step::Key(k)) if name == k),
            KeySelector::Path(pattern) => matches_path(pattern, &path),
        })?;
    if rule.sort == KeySort::Preserve && rule.order.is_empty() {
        return None;
    }
    // Moving references can change their meaning. Block scalar endings depend
    // on the following whitespace, including the document's final newline.
    if map
        .syntax()
        .descendants()
        .any(|n| matches!(n.kind(), PROPERTIES | ALIAS | BLOCK_SCALAR))
    {
        return None;
    }

    let children: Vec<_> = map.syntax().children_with_tokens().collect();
    let mut entries: Vec<Entry> = Vec::new();
    let mut slots = Vec::new();
    let mut seen = HashSet::new();
    let mut start = 0;
    for (i, child) in children.iter().enumerate() {
        let Some(node) = child.as_node() else {
            continue;
        };
        let name = key_name(&BlockMapEntry::cast(node.clone())?)?;
        if !seen.insert(name.clone()) {
            return None;
        }

        // The parser can attach a leading or final inline comment to an
        // enclosing node. Keep those entries fixed, including ignore directives.
        let before = node.first_token()?.prev_token();
        let lines = before
            .as_ref()
            .map_or(0, |t| t.text().matches('\n').count());
        let leading = before
            .and_then(|t| t.prev_token())
            .filter(|t| t.kind() == COMMENT)
            .is_some_and(|t| i == 0 || t.prev_token().is_none_or(|ws| ws.text().contains('\n')));
        let inline = node
            .last_token()?
            .next_token()
            .filter(|t| t.kind() == WHITESPACE && !t.text().contains('\n'))
            .and_then(|t| t.next_token())
            .filter(|t| t.kind() == COMMENT);
        let mut end = i + 1;
        if let Some(comment) = &inline {
            if comment
                .text()
                .trim_start_matches('#')
                .trim_start()
                .starts_with(&ctx.options.ignore_comment_directive)
            {
                return None;
            }
            if children.get(i + 2).and_then(SyntaxElement::as_token) == Some(comment) {
                end += 2;
            }
        }
        let fixed = leading || inline.is_some() && end == i + 1 || should_ignore(node, ctx);
        slots.push(i..end);
        if fixed || lines > 1 {
            entries[start..].sort_by(|a, b| a.compare(b, rule.sort));
            start = entries.len() + usize::from(fixed);
        }
        entries.push(Entry {
            rank: rule
                .order
                .iter()
                .position(|k| k == &name)
                .unwrap_or(usize::MAX),
            lowercase: name.to_lowercase(),
            name,
            range: i..end,
        });
    }
    entries[start..].sort_by(|a, b| a.compare(b, rule.sort));

    // Leave separators in their original slots, moving only entries and
    // their inline comments.
    let mut result = Vec::with_capacity(children.len());
    let mut offset = 0;
    for (slot, entry) in slots.into_iter().zip(entries) {
        result.extend_from_slice(&children[offset..slot.start]);
        result.extend_from_slice(&children[entry.range]);
        offset = slot.end;
    }
    result.extend_from_slice(&children[offset..]);
    Some(result)
}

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
