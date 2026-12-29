# `quoteStyle`

Control whether to quote single-line string values. Use [quotes](./quotes.md)
to choose the quote character.

Possible values:

- `"preserve"`: Keep quoted values quoted and plain values plain.
- `"minimal"`: Remove quotes when the plain spelling is safe in that position.
- `"always"`: Add quotes to plain values that are unambiguously strings.

Default value is `"preserve"`.

## Example for `"preserve"`

```yaml
name: "Ada"
city: London
answer: "yes"
enabled: true
detail: "Room: 12"
```

## Example for `"minimal"`

```yaml
name: Ada
city: London
answer: "yes"
enabled: true
detail: "Room: 12"
```

## Example for `"always"`

```yaml
name: "Ada"
city: "London"
answer: "yes"
enabled: true
detail: "Room: 12"
```

## When quotes are required

The formatter checks for implicit types in both YAML 1.1 and YAML 1.2 Core.
For example, `yes` can mean a boolean in YAML 1.1. Adding or removing quotes
could change its type. The check is conservative and also leaves some
numeric-looking strings such as `1.2.3` in their original style.

By itself this option leaves keys, tagged or anchored scalars, existing
blocks and manually wrapped values alone. Unsupported escape sequences
stay quoted. Flow collections impose additional restrictions on plain
scalars, so `"one, two"` keeps its quotes inside a flow sequence.

With [proseWrap](./prose-wrap.md) set to `"block"`, the formatter measures
the normalized inline spelling before deciding whether to use a block.
When a block becomes inline again, `"preserve"` uses quotes because the
original inline style is unknown. Use `"minimal"` or `"always"` to make the
result independent of the original style.
