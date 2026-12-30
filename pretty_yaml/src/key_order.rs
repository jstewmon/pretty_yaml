use crate::{
    config::{KeyComments, KeyPathSegment, KeySelector, KeySort, ProseWrap},
    printer::{Ctx, is_ignore_comment, keeps_breaks, preserve_block_ending, should_ignore},
    scalar::{block_scalar_value, scalar_value},
};
use rowan::{
    GreenNode, GreenNodeData, GreenToken, Language, NodeOrToken, TextRange, TextSize, ast::AstNode,
};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    ops::Range,
};
use yaml_parser::{
    SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, YamlLanguage,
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
    if token.kind() == SyntaxKind::DOUBLE_QUOTED_SCALAR && text.contains('\\') {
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
            SyntaxKind::BLOCK_MAP_ENTRY => {
                path.push(Step::Key(key_name(&BlockMapEntry::cast(node)?)?))
            }
            SyntaxKind::BLOCK_SEQ_ENTRY => path.push(Step::Item),
            SyntaxKind::BLOCK_MAP_KEY => return None,
            SyntaxKind::BLOCK if node.children().any(|n| n.kind() == SyntaxKind::PROPERTIES) => {
                return None;
            }
            _ => {}
        }
    }
    path.reverse();
    Some(path)
}

struct OrderingRule<'a> {
    order: &'a [String],
    sort: KeySort,
    comments: KeyComments,
}

fn matching_rule<'a>(map: &BlockMap, ctx: &'a Ctx) -> Option<OrderingRule<'a>> {
    let path = mapping_path(map)?;
    let rule = ctx
        .options
        .key_order
        .iter()
        .find(|rule| match &rule.selector {
            KeySelector::Key(name) => matches!(path.last(), Some(Step::Key(k)) if name == k),
            KeySelector::Path(pattern) => matches_path(pattern, &path),
        });
    // Resolve the first match before checking for a no-op. An explicit
    // preserve rule must suppress both later rules and global sorting.
    let sort = rule.and_then(|r| r.sort).unwrap_or(ctx.options.sort_keys);
    let order = rule.map_or(&[][..], |r| r.order.as_slice());
    (sort != KeySort::Preserve || !order.is_empty()).then(|| OrderingRule {
        sort,
        order,
        comments: rule.map(|r| r.comments).unwrap_or_default(),
    })
}

// Offsets stay valid when we change which node owns a run of trivia.
// Scan the compact green tree once, without creating cursors for every key.
#[derive(Default)]
pub(super) struct Index {
    comments: Vec<TextSize>,
    // Token positions on either side of comments, including comments
    // stored outside a mapping by the parser.
    adjacent: Vec<TextSize>,
    references: Vec<TextSize>,
    blocks: Vec<TextSize>,
}

impl Index {
    pub(super) fn new(root: &Root) -> Self {
        let mut index = Self::default();
        index.scan(
            &root.syntax().green(),
            root.syntax().text_range().start(),
            &mut None,
        );
        index
    }

    fn scan(
        &mut self,
        node: &GreenNodeData,
        mut offset: TextSize,
        previous: &mut Option<TextSize>,
    ) {
        for child in node.children() {
            match YamlLanguage::kind_from_raw(child.kind()) {
                SyntaxKind::COMMENT => self.comments.push(offset),
                SyntaxKind::PROPERTIES | SyntaxKind::ALIAS => self.references.push(offset),
                // A quoted value can become a keep-chomped block during reflow.
                SyntaxKind::BLOCK_SCALAR | SyntaxKind::DOUBLE_QUOTED_SCALAR => {
                    self.blocks.push(offset)
                }
                _ => {}
            }
            if let Some(inner) = child.as_node() {
                self.scan(inner, offset, previous);
            } else if child.kind() == SyntaxKind::COMMENT.into() {
                self.adjacent.extend(previous.take());
            } else if child.kind() != SyntaxKind::WHITESPACE.into() {
                if previous.is_none() && !self.comments.is_empty() {
                    self.adjacent.push(offset);
                }
                *previous = Some(offset);
            }
            offset += child.text_len();
        }
    }
}

fn contains(offsets: &[TextSize], node: &SyntaxNode) -> bool {
    let range = node.text_range();
    offsets
        .get(offsets.partition_point(|&p| p < range.start()))
        .is_some_and(|&p| p < range.end())
}

// Rebuild each affected ancestor once. Repeatedly editing a mutable rowan
// tree makes navigation quadratic in the number of siblings.
#[derive(Default)]
struct Edits {
    nodes: HashMap<SyntaxNode, Vec<Edit>>,
}

struct Edit {
    range: Range<usize>,
    tokens: Vec<GreenToken>,
}

impl Edits {
    fn add(&mut self, node: &SyntaxNode, edit: Edit) {
        for ancestor in node.ancestors() {
            if self.nodes.contains_key(&ancestor) {
                break;
            }
            self.nodes.insert(ancestor, Vec::new());
        }
        self.nodes
            .get_mut(node)
            .expect("expected an edit list for the affected node")
            .push(edit);
    }

    fn move_run(&mut self, target: &SyntaxNode, pos: usize, mut run: Vec<SyntaxToken>) {
        let Some(first) = run.last() else { return };
        let start = first.index();
        self.add(
            &first
                .parent()
                .expect("expected a parent for comment trivia"),
            Edit {
                range: start..start + run.len(),
                tokens: vec![],
            },
        );
        run.reverse();
        self.add(
            target,
            Edit {
                range: pos..pos,
                tokens: run.iter().map(|t| t.green().to_owned()).collect(),
            },
        );
    }

    fn rebuild(&mut self, node: &SyntaxNode) -> GreenNode {
        let Some(mut edits) = self.nodes.remove(node) else {
            return node.green().into_owned();
        };
        edits.sort_unstable_by_key(|edit| edit.range.start);
        let mut children = Vec::new();
        let mut edits = edits.into_iter().peekable();
        let mut skip_to = 0;
        for (i, child) in node.children_with_tokens().enumerate() {
            while let Some(edit) = edits.next_if(|e| e.range.start == i) {
                skip_to = edit.range.end;
                children.extend(edit.tokens.into_iter().map(NodeOrToken::Token));
            }
            if i >= skip_to {
                children.push(match child {
                    NodeOrToken::Node(n) => self.rebuild(&n).into(),
                    NodeOrToken::Token(t) => t.green().to_owned().into(),
                });
            }
        }
        GreenNode::new(node.kind().into(), children)
    }
}

pub(super) fn prepare_comments(root: &Root, ctx: &Ctx) -> Option<Root> {
    let mut edits = Edits::default();
    let mut sequence_maps = HashMap::new();
    for &offset in &ctx.key_order_index.comments {
        // covering_element uses binary search even for very wide mappings.
        let comment = root
            .syntax()
            .covering_element(TextRange::at(offset, 1.into()))
            .into_token()?;
        // Comments already in a mapping move with their entry during sorting.
        let owner = comment.parent()?.kind();
        if owner == SyntaxKind::BLOCK_MAP {
            continue;
        }
        let Some(ws) = comment
            .next_token()
            .filter(|t| t.kind() == SyntaxKind::WHITESPACE)
        else {
            continue;
        };
        let Some(first) = ws.next_token().filter(|t| t.kind() != SyntaxKind::COMMENT) else {
            continue;
        };
        let Some(entry) = first
            .parent_ancestors()
            .find(|n| n.kind() == SyntaxKind::BLOCK_MAP_ENTRY)
        else {
            continue;
        };
        if entry.text_range().start() != first.text_range().start() {
            continue;
        }
        let Some(map) = entry.parent().and_then(BlockMap::cast) else {
            continue;
        };
        if entry.index() > 0 {
            // A later entry already proves there are at least two keys. Looking
            // up the second key here would rescan the first gap for every run.
            if owner != SyntaxKind::BLOCK_SEQ
                || !*sequence_maps
                    .entry(map.syntax().text_range())
                    .or_insert_with(|| matching_rule(&map, ctx).is_some())
            {
                continue;
            }
            let run = sequence_comments(comment, &ws);
            let pos = ws.index();
            edits.move_run(map.syntax(), pos, run);
        } else if ws.text().contains('\n')
            && matching_rule(&map, ctx).is_some_and(|rule| rule.comments == KeyComments::Attach)
            && entry.next_sibling().is_some()
        {
            let root_map = map.syntax().parent()?.parent()?.kind() == SyntaxKind::DOCUMENT;
            let run = first_key_comments(ws, root_map);
            edits.move_run(map.syntax(), 0, run);
        }
    }
    if edits.nodes.is_empty() {
        return None;
    }
    Root::cast(SyntaxNode::new_root(edits.rebuild(root.syntax())))
}

// Collect in reverse order, as expected by Edits::move_run.
fn sequence_comments(comment: SyntaxToken, ws: &SyntaxToken) -> Vec<SyntaxToken> {
    let mut run = vec![];
    let mut last = comment;
    while let Some(space) = last
        .prev_sibling_or_token()
        .and_then(SyntaxElement::into_token)
    {
        if space.kind() != SyntaxKind::WHITESPACE
            || !space.text().contains('\n')
            || indent(&space) != indent(ws)
        {
            break;
        }
        run.push(last);
        run.push(space.clone());
        let Some(prev) = space
            .prev_sibling_or_token()
            .and_then(SyntaxElement::into_token)
            .filter(|t| t.kind() == SyntaxKind::COMMENT)
        else {
            break;
        };
        last = prev;
    }
    run
}

fn first_key_comments(ws: SyntaxToken, root_map: bool) -> Vec<SyntaxToken> {
    let mut run = vec![];
    let mut after = ws;
    // Keep the document header outside the mapping. Nested
    // comment groups need their own separators in the map.
    while after.kind() == SyntaxKind::WHITESPACE
        && after.text().contains('\n')
        && (!root_map || after.text().matches('\n').count() == 1)
    {
        let Some(c) = after
            .prev_sibling_or_token()
            .and_then(SyntaxElement::into_token)
            .filter(|t| t.kind() == SyntaxKind::COMMENT)
        else {
            break;
        };
        if !aligned(&c, &after) {
            break;
        }
        run.push(after);
        run.push(c.clone());
        let Some(prev) = c
            .prev_sibling_or_token()
            .and_then(SyntaxElement::into_token)
        else {
            break;
        };
        after = prev;
    }
    run
}

fn indent(ws: &SyntaxToken) -> &str {
    ws.text().rsplit('\n').next().unwrap_or_default()
}

fn aligned(comment: &SyntaxToken, after: &SyntaxToken) -> bool {
    match comment.prev_token() {
        None => indent(after).is_empty(),
        Some(ws) => {
            ws.kind() == SyntaxKind::WHITESPACE
                && ws.text().contains('\n')
                && indent(&ws) == indent(after)
        }
    }
}

fn leading_start(children: &[SyntaxElement], mut i: usize) -> usize {
    while i >= 2 {
        let Some(comment) = children[i - 2]
            .as_token()
            .filter(|t| t.kind() == SyntaxKind::COMMENT)
        else {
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
    if contains(&ctx.key_order_index.references, node) {
        return true;
    }
    if !contains(&ctx.key_order_index.blocks, node) {
        return false;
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
        || last.kind() == SyntaxKind::DOUBLE_QUOTED_SCALAR
            && scalar_value(&last).is_some_and(|v| v.ends_with("\n\n"))
}

fn comment_range(
    children: &[SyntaxElement],
    i: usize,
    node: &SyntaxNode,
    map: &BlockMap,
    comments: KeyComments,
    ctx: &Ctx,
) -> Option<(Range<usize>, usize, bool)> {
    // The parser can attach a leading or final inline comment to an
    // enclosing node. Keep those entries fixed, including ignore directives.
    let begin = if comments == KeyComments::Attach {
        leading_start(children, i)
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
    let header =
        begin == 0 && lines > 1 && map.syntax().parent()?.parent()?.kind() == SyntaxKind::DOCUMENT;
    let leading = !header
        && before
            .and_then(|t| t.prev_token())
            .filter(|t| t.kind() == SyntaxKind::COMMENT)
            .is_some_and(|t| {
                begin == 0 || t.prev_token().is_none_or(|ws| ws.text().contains('\n'))
            });
    let inline = node
        .last_token()?
        .next_token()
        .filter(|t| t.kind() == SyntaxKind::WHITESPACE && !t.text().contains('\n'))
        .and_then(|t| t.next_token())
        .filter(|t| t.kind() == SyntaxKind::COMMENT);
    let mut end = i + 1;
    if let Some(comment) = &inline {
        if is_ignore_comment(comment, ctx) {
            return None;
        }
        if children.get(i + 2).and_then(SyntaxElement::as_token) == Some(comment) {
            end += 2;
        }
    }
    let fixed = leading || inline.is_some() && end == i + 1 || should_ignore(node, ctx);
    Some((begin..end, lines, fixed))
}

pub(super) fn ordered_children(map: &BlockMap, ctx: &Ctx) -> Option<Vec<SyntaxElement>> {
    map.entries().nth(1)?;
    let rule = matching_rule(map, ctx)?;
    let children: Vec<_> = map.syntax().children_with_tokens().collect();
    let mut entries: Vec<Entry> = Vec::new();
    let mut slots = Vec::new();

    let mut start = 0;
    for (i, child) in children.iter().enumerate() {
        let Some(node) = child.as_node() else {
            continue;
        };
        let name = key_name(&BlockMapEntry::cast(node.clone())?)?;

        let (range, lines, pinned) = if contains(&ctx.key_order_index.adjacent, node) {
            comment_range(&children, i, node, map, rule.comments, ctx)?
        } else {
            let lines = i
                .checked_sub(1)
                .and_then(|j| children[j].as_token())
                .map_or(0, |ws| ws.text().matches('\n').count());
            (i..i + 1, lines, false)
        };
        let fixed = pinned || fixed_entry(node, ctx);
        slots.push(range.clone());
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
            lowercase: match rule.sort {
                KeySort::CaseSensitive | KeySort::Preserve => String::new(),
                _ => name.to_lowercase(),
            },
            name,
            range,
        });
    }
    entries[start..].sort_by(|a, b| a.compare(b, rule.sort));

    // Small mappings are common. Avoid hashing or cloning their key names.
    if entries.len() <= 8 {
        for (i, entry) in entries.iter().enumerate() {
            if entries[..i].iter().any(|other| other.name == entry.name) {
                return None;
            }
        }
    } else {
        let mut seen = HashSet::with_capacity(entries.len());
        if !entries.iter().all(|e| seen.insert(&e.name)) {
            return None;
        }
    }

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
