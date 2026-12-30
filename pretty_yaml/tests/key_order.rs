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
        comments: KeyComments::default(),
        sort: Some(sort),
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
        let mut options = FormatOptions::default();
        options.language.sort_keys = sort;
        assert_eq!(format_text(input, &options).unwrap(), expected);
    }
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
        let mut options = FormatOptions::default();
        options.language.sort_keys = KeySort::CaseSensitive;
        assert_eq!(format_text(input, &options).unwrap(), default);
    }
}

fn pin() -> KeyOrderRule {
    KeyOrderRule {
        comments: KeyComments::Pin,
        ..all(KeySort::CaseSensitive)
    }
}

#[test]
fn unterminated_blocks_only_depend_on_applicable_rules() {
    let input = "z: 1\na: |\n  text";
    let default = format_text(input, &FormatOptions::default()).unwrap();
    check(input, input, vec![all(KeySort::CaseSensitive)]);
    check(input, &default, vec![all(KeySort::Preserve)]);
    check(
        input,
        &default,
        vec![KeyOrderRule {
            selector: KeySelector::Key("absent".into()),
            ..all(KeySort::CaseSensitive)
        }],
    );
    check(
        input,
        &default,
        vec![all(KeySort::Preserve), all(KeySort::CaseSensitive)],
    );
}

#[test]
fn comment_after_indentless_sequence_belongs_to_the_next_key() {
    let input =
        "m:\n  zeta: 1\n  yank:\n  - x\n  # about beta\n  beta: 1\n  delta: 2\n  alpha: 3\n";
    for (rule, expected) in [
        (
            pin(),
            "m:\n  yank:\n  - x\n  zeta: 1\n  # about beta\n  beta: 1\n  alpha: 3\n  delta: 2\n",
        ),
        (
            all(KeySort::CaseSensitive),
            "m:\n  alpha: 3\n  # about beta\n  beta: 1\n  delta: 2\n  yank:\n  - x\n  zeta: 1\n",
        ),
    ] {
        for indent in [true, false] {
            let mut options = FormatOptions::default();
            options.language.indent_block_sequence_in_map = indent;
            options.language.key_order = vec![rule.clone()];
            let expected = if indent {
                expected.replace("  - x", "    - x")
            } else {
                expected.to_owned()
            };
            for source in [
                input.to_owned(),
                input.replace("  - x", "    - x"),
                expected.clone(),
            ] {
                assert_eq!(format_text(&source, &options).unwrap(), expected);
            }
        }
    }
}

#[test]
fn wide_mapping_with_many_comment_moves() {
    use std::fmt::Write;
    let header = "# Inventory\n\nwidgets:\n";
    let mut input = header.to_owned();
    let mut expected = header.to_owned();
    for i in (0..512).rev() {
        writeln!(
            input,
            "  widget_{i:03}:\n    # about zeta {i}\n    zeta: {i}\n    alpha: true"
        )
        .unwrap();
    }
    for i in 0..512 {
        writeln!(
            expected,
            "  widget_{i:03}:\n    alpha: true\n    # about zeta {i}\n    zeta: {i}"
        )
        .unwrap();
    }
    check(&input, &expected, vec![all(KeySort::CaseSensitive)]);
}

#[test]
fn sequence_comment_rules_are_scoped_to_each_mapping() {
    let mut options = FormatOptions::default();
    options.language.indent_block_sequence_in_map = false;
    options.language.key_order = vec![KeyOrderRule {
        selector: KeySelector::Key("selected".into()),
        ..all(KeySort::CaseSensitive)
    }];
    let original =
        "  zulu:\n  - x\n  # bravo\n  bravo: 2\n  delta:\n  - z\n  # alpha\n  alpha: 1\n";
    let sorted = "  # alpha\n  alpha: 1\n  # bravo\n  bravo: 2\n  delta:\n  - z\n  zulu:\n  - x\n";
    let input = format!("before:\n{original}selected:\n{original}after:\n{original}");
    let expected = format!("before:\n{original}selected:\n{sorted}after:\n{original}");
    assert_eq!(format_text(&input, &options).unwrap(), expected);
    assert_eq!(format_text(&expected, &options).unwrap(), expected);
}
