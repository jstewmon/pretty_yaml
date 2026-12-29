use crate::{
    config::{KeyComments, KeyOrderRule, KeyPathSegment, KeySelector, KeySort, ProseWrap},
    printer::{Ctx, keeps_breaks, preserve_block_ending, should_ignore},
    scalar::{block_scalar_value, scalar_value},
};
use rowan::ast::AstNode;
use std::{cmp::Ordering, collections::HashSet, ops::Range};
use yaml_parser::{
    SyntaxElement,
    SyntaxKind::*,
    SyntaxNode, SyntaxToken,
    ast::{BlockMap, BlockMapEntry, BlockScalar, Root},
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
    if token.kind() == DOUBLE_QUOTED_SCALAR && text.contains('\\') {
        return None;
    }
    scalar_value(&token)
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

fn matching_rule<'a>(map: &BlockMap, ctx: &'a Ctx) -> Option<&'a KeyOrderRule> {
    let path = mapping_path(map)?;
    ctx.options
        .key_order
        .iter()
        .find(|rule| match &rule.selector {
            KeySelector::Key(name) => matches!(path.last(), Some(Step::Key(k)) if name == k),
            KeySelector::Path(pattern) => matches_path(pattern, &path),
        })
        .filter(|rule| rule.sort != KeySort::Preserve || !rule.order.is_empty())
}

// The parser can put comments in the preceding indentless sequence or
// outside the first entry's map. Reparent trivia without changing the text
// so that sorting and indentation agree about the comment's owner.
pub(super) fn prepare_comments(root: &Root, ctx: &Ctx) -> Option<Root> {
    if ctx.options.key_order.is_empty()
        || !root
            .syntax()
            .descendants_with_tokens()
            .any(|t| t.kind() == COMMENT)
    {
        return None;
    }
    let copy = root.syntax().clone_for_update();
    let maps: Vec<_> = copy.descendants().filter_map(BlockMap::cast).collect();
    for map in maps {
        let Some(rule) = matching_rule(&map, ctx) else {
            continue;
        };
        if map.entries().nth(1).is_none() {
            continue;
        }
        let entries: Vec<_> = map.entries().collect();
        for (index, entry) in entries.iter().enumerate() {
            let first = entry.syntax().first_token()?;
            let Some(ws) = first.prev_token().filter(|t| t.kind() == WHITESPACE) else {
                continue;
            };
            let Some(comment) = ws.prev_token().filter(|t| t.kind() == COMMENT) else {
                continue;
            };
            if comment.parent().is_some_and(|p| p.kind() == BLOCK_SEQ) && index > 0 {
                let mut run = vec![];
                let mut last = comment;
                while let Some(space) = last
                    .prev_sibling_or_token()
                    .and_then(SyntaxElement::into_token)
                {
                    if space.kind() != WHITESPACE
                        || !space.text().contains('\n')
                        || indent(&space) != indent(&ws)
                    {
                        break;
                    }
                    run.push(last.into());
                    run.push(space.clone().into());
                    let Some(prev) = space
                        .prev_sibling_or_token()
                        .and_then(SyntaxElement::into_token)
                        .filter(|t| t.kind() == COMMENT)
                    else {
                        break;
                    };
                    last = prev;
                }
                let pos = ws.index();
                map.syntax()
                    .splice_children(pos..pos, run.into_iter().rev());
            } else if index == 0 && rule.comments == KeyComments::Attach && ws.text().contains('\n')
            {
                let mut run = vec![];
                let mut after = ws;
                // Keep the document header outside the mapping. Nested
                // comment groups need their own separators in the map.
                let root_map = map.syntax().parent()?.parent()?.kind() == DOCUMENT;
                while after.kind() == WHITESPACE
                    && after.text().contains('\n')
                    && (!root_map || after.text().matches('\n').count() == 1)
                {
                    let Some(c) = after
                        .prev_sibling_or_token()
                        .and_then(SyntaxElement::into_token)
                        .filter(|t| t.kind() == COMMENT)
                    else {
                        break;
                    };
                    if !aligned(&c, &after) {
                        break;
                    }
                    run.push(after.into());
                    run.push(c.clone().into());
                    let Some(prev) = c
                        .prev_sibling_or_token()
                        .and_then(SyntaxElement::into_token)
                    else {
                        break;
                    };
                    after = prev;
                }
                map.syntax().splice_children(0..0, run.into_iter().rev());
            }
        }
    }
    Root::cast(copy)
}

fn indent(ws: &SyntaxToken) -> &str {
    ws.text().rsplit('\n').next().unwrap_or_default()
}

fn aligned(comment: &SyntaxToken, after: &SyntaxToken) -> bool {
    match comment.prev_token() {
        None => indent(after).is_empty(),
        Some(ws) => {
            ws.kind() == WHITESPACE && ws.text().contains('\n') && indent(&ws) == indent(after)
        }
    }
}

fn leading_start(children: &[SyntaxElement], mut i: usize) -> usize {
    while i >= 2 {
        let Some(comment) = children[i - 2].as_token().filter(|t| t.kind() == COMMENT) else {
            break;
        };
        let Some(ws) = children[i - 1].as_token() else {
            break;
        };
        if ws.text().matches('\n').count() != 1 || !aligned(comment, ws) {
            break;
        }
        i -= 2;
    }
    i
}

fn fixed_entry(node: &SyntaxNode, ctx: &Ctx) -> bool {
    // References and their definitions cannot cross each other. Only the
    // entry containing one needs to be a boundary for the surrounding map.
    if node
        .descendants()
        .any(|n| matches!(n.kind(), PROPERTIES | ALIAS))
    {
        return true;
    }
    let Some(last) = node.last_token() else {
        return true;
    };
    if preserve_block_ending(&last) {
        return true;
    }
    if !matches!(ctx.options.prose_wrap, ProseWrap::Block) {
        return keeps_breaks(&last);
    }
    // Block mode can generate keep chomping or reduce it to a single break.
    keeps_breaks(&last)
        && last
            .parent()
            .and_then(BlockScalar::cast)
            .and_then(|scalar| block_scalar_value(&scalar))
            .is_none_or(|value| value.ends_with("\n\n") || value.starts_with(char::is_whitespace))
        || last.kind() == DOUBLE_QUOTED_SCALAR
            && scalar_value(&last).is_some_and(|v| v.ends_with("\n\n"))
}

pub(super) fn ordered_children(map: &BlockMap, ctx: &Ctx) -> Option<Vec<SyntaxElement>> {
    map.entries().nth(1)?;
    let rule = matching_rule(map, ctx)?;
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
        let begin = if rule.comments == KeyComments::Attach {
            leading_start(&children, i)
        } else {
            i
        };
        let before = children[begin]
            .as_node()
            .and_then(|n| n.first_token())
            .or_else(|| children[begin].as_token().cloned())?
            .prev_token();
        let lines = before
            .as_ref()
            .map_or(0, |t| t.text().matches('\n').count());
        let header = begin == 0 && lines > 1 && map.syntax().parent()?.parent()?.kind() == DOCUMENT;
        let leading = !header
            && before
                .and_then(|t| t.prev_token())
                .filter(|t| t.kind() == COMMENT)
                .is_some_and(|t| {
                    begin == 0 || t.prev_token().is_none_or(|ws| ws.text().contains('\n'))
                });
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
        let fixed = fixed_entry(node, ctx)
            || leading
            || inline.is_some() && end == i + 1
            || should_ignore(node, ctx);
        slots.push(begin..end);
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
            range: begin..end,
        });
    }
    entries[start..].sort_by(|a, b| a.compare(b, rule.sort));

    // Leave separators in their original slots, moving only entries and
    // their attached comments.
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
