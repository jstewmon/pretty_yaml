# `sortKeys`

Sort eligible block mappings. The default is `"preserve"`. This option works on its own and respects the same [comment and safety boundaries](./key-order.md#scope) as `keyOrder`.

```json
{ "sortKeys": "caseSensitive" }
```

Multiword sort modes also accept kebab-case spellings such as `case-sensitive`.

For input keys `beta, Apple, apple, Beta`, the available modes produce these orders.

| `sortKeys` | Result |
| --- | --- |
| `preserve` (default) | beta, Apple, apple, Beta |
| `caseSensitive` | Apple, Beta, apple, beta |
| `caseInsensitive` | Apple, apple, beta, Beta |
| `upperFirst` | Apple, apple, Beta, beta |
| `lowerFirst` | apple, Apple, beta, Beta |

`caseSensitive` uses Unicode scalar order. The other three sorting modes compare Unicode lowercase strings. Equal lowercase strings retain their relative order in `caseInsensitive`. For ties, `upperFirst` uses the original strings in ascending scalar order and `lowerFirst` uses descending order. These comparisons are locale independent.

## Prioritizing directive parameters

Use [keyOrder](./key-order.md) to list parameters that should come first. The remaining keys inherit `sortKeys` unless the first matching rule specifies its own `sort`.

```json
{
  "sortKeys": "caseSensitive",
  "keyOrder": [
    { "key": "$base", "order": ["name", "arguments"] },
    {
      "path": ["**", "$edit", "[]"],
      "order": ["delete", "insert_after", "insert_before", "replace", "items"]
    }
  ]
}
```

For this input

```yaml
$edit:
  - items: [one]
    replace: old
    delete: obsolete
$base:
  version: 2
  arguments: []
  name: example
  author: ops
```

the formatter produces

```yaml
$base:
  name: example
  arguments: []
  author: ops
  version: 2
$edit:
  - delete: obsolete
    replace: old
    items: [one]
```
