# `proseWrap`

Control how the formatter wraps scalar values.

Possible values:

- `"preserve"`: Don't change how prose is wrapped.
- `"always"`: Wrap plain scalars if they exceed the print width.
- `"block"`: Reformat eligible strings as inline, folded or literal scalars based on their value and the available width.

Default value is `"preserve"`.

## Example for `"preserve"`

```yaml
description: Lorem ipsum dolor sit amet, consectetur adipiscing elit. Donec ac ullamcorper turpis. Curabitur facilisis ut libero a varius. Vivamus nec diam volutpat, semper augue a, semper sapien. Integer ornare ut.
```

## Example for `"always"`

```yaml
description: Lorem ipsum dolor sit amet, consectetur adipiscing elit. Donec ac
  ullamcorper turpis. Curabitur facilisis ut libero a varius. Vivamus nec diam
  volutpat, semper augue a, semper sapien. Integer ornare ut.
```

## Example for `"block"`

With `printWidth` set to 32, the formatter wraps the description and keeps
the two lines of the address together.

```yaml
description: >-
  The quick brown fox jumps over
  the lazy dog.
address: |-
  First line
  Second line
```

The formatter measures the whole line, including the key and indentation.
It wraps at single spaces and leaves long words intact. If you increase
the print width, a folded block can fit on one line again.
[quoteStyle](./quote-style.md) controls whether that line uses quotes.

Adjacent lines of text stay together in a literal block, even if a line
exceeds the print width. Paragraphs separated by blank lines can fold
when wrapping saves enough space to justify the extra blank lines.

The formatter chooses the chomping indicator from the decoded value.

| Trailing newlines | Literal | Folded |
| --- | --- | --- |
| None | `\|-` | `>-` |
| One | `\|` | `>` |
| Two or more | `\|+` | `>+` |

For example, `"first\nsecond\n\n"` becomes a literal block with `|+`.
If a paragraph with the same ending wraps at the configured width, it
uses `>+`. Reformatting preserves the number of trailing newlines.

## Where block wrapping applies

Use this mode for values in block mappings and items in block sequences.
It handles plain and quoted strings as well as existing blocks. Plain
values must read as strings in both YAML 1.1 and YAML 1.2 Core.

Keys, flow collections, root scalars, tags, anchors and inline comments
are excluded. Blocks with explicit indentation or header comments retain
their style. Significant whitespace, unsupported escapes and a missing
final line break can also prevent conversion.

Use the [ignore directive](./ignore-comment-directive.md) to keep an
entry’s manual wrapping.
