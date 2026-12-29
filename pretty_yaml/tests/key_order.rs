use pretty_yaml::{config::*, format_text};

fn check(input: &str, expected: &str, rules: Vec<KeyOrderRule>) {
    let mut options = FormatOptions::default();
    options.language.key_order = rules;
    let output = format_text(input, &options).unwrap();
    assert_eq!(output, expected, "{input}");
    assert_eq!(format_text(&output, &options).unwrap(), output);
}

fn all(sort: KeySort) -> KeyOrderRule {
    KeyOrderRule {
        selector: KeySelector::Path(vec![KeyPathSegment::Name("**".into())]),
        order: vec![],
        sort,
    }
}

#[test]
fn case_order_and_stable_ties() {
    let input = "beta: 1\nApple: 2\napple: 3\nBeta: 4\n";
    check(input, input, vec![]);
    check(input, input, vec![all(KeySort::Preserve)]);
    for (sort, expected) in [
        (
            KeySort::CaseSensitive,
            "Apple: 2\nBeta: 4\napple: 3\nbeta: 1\n",
        ),
        (
            KeySort::CaseInsensitive,
            "Apple: 2\napple: 3\nbeta: 1\nBeta: 4\n",
        ),
        (
            KeySort::UpperFirst,
            "Apple: 2\napple: 3\nBeta: 4\nbeta: 1\n",
        ),
        (
            KeySort::LowerFirst,
            "apple: 3\nApple: 2\nbeta: 1\nBeta: 4\n",
        ),
    ] {
        check(input, expected, vec![all(sort)]);
    }
}

#[test]
fn root_only_with_pinned_keys() {
    let rule = KeyOrderRule {
        selector: KeySelector::Path(vec![]),
        order: vec!["missing".into(), "zulu".into()],
        sort: KeySort::CaseSensitive,
    };
    check(
        "beta: 1\nalpha: 2\nzulu:\n  beta: 1\n  alpha: 2\n",
        "zulu:\n  beta: 1\n  alpha: 2\nalpha: 2\nbeta: 1\n",
        vec![rule],
    );
}

#[test]
fn unsafe_mappings_keep_their_order() {
    for input in [
        "zulu: 1\nalpha: 2\n'zulu': 3\n",
        "zulu: 1\ntrue: 2\nalpha: 3\n",
        "zulu: 1\nON: 2\nalpha: 3\n",
        "zulu: 1\n2025-03-14: 2\nalpha: 3\n",
        "zulu: 1\n0x10: 2\nalpha: 3\n",
        "zulu: 1\n<<: {other: 2}\nalpha: 3\n",
        "zulu: &base 1\nalpha: *base\n",
        "zulu: !custom 1\nalpha: 2\n",
        "zulu: 1\nalpha: |+\n  text\n\n",
        "zulu: 1\n? [a, b]\n: 2\nalpha: 3\n",
        "{zulu: 1, alpha: 2}\n",
    ] {
        let default = format_text(input, &FormatOptions::default()).unwrap();
        check(input, &default, vec![all(KeySort::CaseSensitive)]);
    }
}

#[test]
fn inline_comment_before_a_blank_line_does_not_pin_the_next_key() {
    check(
        "zulu: 1\nbeta: 2 # beta\n\necho: 3\nalpha: 4\n",
        "beta: 2 # beta\nzulu: 1\n\nalpha: 4\necho: 3\n",
        vec![all(KeySort::CaseSensitive)],
    );
}

#[test]
fn comments_outside_a_nested_mapping_stay_with_their_keys() {
    check(
        "zulu:\n  # first\n  delta: 4\n  charlie: 3\n  beta: 2\n  alpha: 1 # last\nbravo: 5\n",
        "bravo: 5\nzulu:\n  # first\n  delta: 4\n  beta: 2\n  charlie: 3\n  alpha: 1 # last\n",
        vec![all(KeySort::CaseSensitive)],
    );
}

#[test]
fn recursive_path_distinguishes_sequence_steps_and_literal_keys() {
    let rule = KeyOrderRule {
        selector: KeySelector::Path(
            ["**", "steps", "[]", "$edit"]
                .map(|s| KeyPathSegment::Name(s.into()))
                .into(),
        ),
        ..all(KeySort::CaseSensitive)
    };
    check(
        "steps:\n  - $edit:\n      z: 1\n      a: 2\n  - $edit:\n      z: 3\n      a: 4\n",
        "steps:\n  - $edit:\n      a: 2\n      z: 1\n  - $edit:\n      a: 4\n      z: 3\n",
        vec![rule.clone()],
    );
    let input = "steps:\n  \"[]\":\n    $edit:\n      z: 1\n      a: 2\n";
    check(input, input, vec![rule.clone()]);
    check(
        "steps:\n  more:\n    steps:\n      - $edit:\n          z: 1\n          a: 2\n",
        "steps:\n  more:\n    steps:\n      - $edit:\n          a: 2\n          z: 1\n",
        vec![rule],
    );
}

#[test]
fn skipped_parent_does_not_suppress_independent_children() {
    check(
        "zulu: &ref text\nbeta: *ref\nalpha:\n  zulu: 1\n  alpha: 2\n",
        "zulu: &ref text\nbeta: *ref\nalpha:\n  alpha: 2\n  zulu: 1\n",
        vec![all(KeySort::CaseSensitive)],
    );
}

#[test]
fn explicit_scalar_keys_sort_before_the_printer_simplifies_them() {
    check(
        "? sky\n: blue\nsea: green\n",
        "sea: green\nsky: blue\n",
        vec![all(KeySort::CaseSensitive)],
    );
}
