# `keyOrder`

Order the direct children of selected block mappings. The default is `[]`, which preserves source order everywhere.

## Example

Put the target and operation first in each `$edit`, preserve the order of `steps` parameters, and sort other mappings alphabetically.

```json
{
  "keyOrder": [
    { "key": "$edit", "order": ["path", "op", "value"], "sort": "upperFirst" },
    { "path": ["steps", "[]"], "sort": "preserve" },
    { "path": ["**"], "sort": "upperFirst" }
  ]
}
```

Given this input

```yaml
steps:
  - name: Update retries
    $edit:
      note: temporary
      value: 3
      op: replace
      author: ops
      path: /retries
```

the formatter produces

```yaml
steps:
  - name: Update retries
    $edit:
      path: /retries
      op: replace
      value: 3
      author: ops
      note: temporary
```

## Matching

The first matching rule wins. Each rule requires exactly one selector and at least one of `order` and `sort`. Each mapping matches independently, starting at the root of each document.

- `key` matches a mapping directly assigned to that literal key at any depth.
- `path` matches the entire path. Use `[]` for the root, `["**"]` for all mappings and `["profiles", "*", "steps", "[]", "$edit"]` for edits in each profile's steps.
- In a path, `"*"` matches one mapping key, `"[]"` matches one sequence item and `"**"` matches zero or more steps of either kind. Use `{ "key": "*" }` to match a literal wildcard name.

## Ordering

`order` lists keys to place first. Missing keys have no effect. Selectors and listed names always match case-sensitive string values. `sort` applies to the remaining keys, or all keys if `order` is omitted.

Multiword sort modes also accept kebab-case spellings such as `case-sensitive`.

For input keys `beta, Apple, apple, Beta`, the available modes produce these orders.

| `sort` | Result |
| --- | --- |
| `preserve` (default) | beta, Apple, apple, Beta |
| `caseSensitive` | Apple, Beta, apple, beta |
| `caseInsensitive` | Apple, apple, beta, Beta |
| `upperFirst` | Apple, apple, Beta, beta |
| `lowerFirst` | apple, Apple, beta, Beta |

`caseSensitive` uses Unicode scalar order. The other three sorting modes compare Unicode lowercase strings. Equal lowercase strings retain their relative order in `caseInsensitive`. For ties, `upperFirst` uses the original strings in ascending scalar order and `lowerFirst` uses descending order. These comparisons are locale independent.

## Comments

By default, adjacent full-line comments move with the key immediately below them at the same indentation. Set `"comments": "pin"` on a rule to keep those entries in place and sort each side independently.

```json
{ "keyOrder": [{ "path": ["**"], "sort": "caseSensitive" }] }
```

For example, given this mapping

```yaml
zeta: 1
# About beta
beta: 2
alpha: 3
```

the rule produces

```yaml
alpha: 3
# About beta
beta: 2
zeta: 1
```

The default also applies to the first key in a document. Leave a blank line after a file header to keep it at the top while the keys sort in either mode. Elsewhere, detached comments and blank lines separate groups. A comment aligned with the mapping keys after an unindented sequence belongs to the following key.

## Scope

- Sequence items and flow mappings retain their order. Ignored entries stay fixed and separate groups. Inline comments move with their entries unless the parser attaches the comment outside the mapping, in which case the entry stays fixed.
- Mappings with duplicate, complex, ambiguous or non-string keys, merge keys, multiline keys or double-quoted keys with escapes retain their order. Paths through unsupported keys are skipped.
- Entries containing anchors, aliases or tags stay fixed and separate groups. Mappings inside anchored or tagged blocks retain their order. Ordinary block scalars can move. Entries with significant trailing breaks or unterminated blocks stay fixed, including strings that will become keep-chomped blocks under `proseWrap: "block"`.
- An invalid rule disables the entire rule list in dprint and reports a diagnostic. This prevents a broad fallback from overriding a malformed exception.
