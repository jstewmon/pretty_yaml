# `proseWrap`

Control how the formatter wraps scalar values.

Possible values:

- `"preserve"`: Don't change how prose is wrapped.
- `"always"`: Wrap plain scalars if they exceed the print width.
- `"block"`: Use folded blocks for long prose and literal blocks for multiline strings whose lines fit.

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

With a print width of 32, this input

```yaml
description: "The quick brown fox jumps over the lazy dog."
address: "First line\nSecond line"
```

becomes

```yaml
description: >-
  The quick brown fox jumps over
  the lazy dog.
address: |-
  First line
  Second line
```

The formatter considers the whole line, including the key and indentation.
It wraps at single spaces and leaves long words intact.
Multiline strings use a literal block if every content line fits.
Otherwise a folded block wraps the long lines and inserts an empty line
for each newline in the value. Lines with extra indentation or repeated
spaces stay literal. The formatter selects strip, clip or keep chomping for zero,
one or multiple trailing newlines, respectively.
A source line break within a quoted string can represent a space.
Manual wrapping within a single paragraph stays in place.

Conversion applies to plain prose that reads as a string under both YAML 1.1
and YAML 1.2 Core, and to quoted strings
in block mapping values and block sequence items. Keys, flow collections,
existing blocks, tagged or anchored values, and values with inline comments
keep their scalar style under this option.
The formatter skips conversion for unsupported escapes, repeated spaces in
single-line prose and leading or trailing whitespace that could be lost.
