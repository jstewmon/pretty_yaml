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
        comments: KeyComments::default(),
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
        "bravo: 5\nzulu:\n  beta: 2\n  charlie: 3\n  # first\n  delta: 4\n  alpha: 1 # last\n",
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

fn pin() -> KeyOrderRule {
    KeyOrderRule {
        comments: KeyComments::Pin,
        ..all(KeySort::CaseSensitive)
    }
}

#[test]
fn leading_comments_follow_keys_by_default() {
    let input = "b: 1\n# about c\n# more\nc: 2\na: 3\n";
    check(input, input, vec![pin()]);
    check(
        input,
        "a: 3\nb: 1\n# about c\n# more\nc: 2\n",
        vec![all(KeySort::CaseSensitive)],
    );
    check(
        "# about z\nz: 1\na: 2\n",
        "a: 2\n# about z\nz: 1\n",
        vec![all(KeySort::CaseSensitive)],
    );
    check(
        "m:\n  # about z\n  z: 1\n  a: 2\n",
        "m:\n  a: 2\n  # about z\n  z: 1\n",
        vec![all(KeySort::CaseSensitive)],
    );
}

#[test]
fn detached_headers_and_ignore_directives_stay_put() {
    for rule in [pin(), all(KeySort::CaseSensitive)] {
        check(
            "# generated\n\nz: 1\nb: 2\na: 3\n",
            "# generated\n\na: 3\nb: 2\nz: 1\n",
            vec![rule],
        );
    }
    check(
        "# generated\nz: 1\nb: 2\na: 3\n",
        "# generated\nz: 1\na: 3\nb: 2\n",
        vec![pin()],
    );
    check(
        "# generated\n\n# about z\nz: 1\n# about a\na: 2\n",
        "# generated\n\n# about a\na: 2\n# about z\nz: 1\n",
        vec![all(KeySort::CaseSensitive)],
    );
    let detached = "z: 1\n# section\n\nb: 2\na: 3\n";
    check(detached, detached, vec![all(KeySort::CaseSensitive)]);
    check(
        "z: 1\n# pretty-yaml-ignore\nb:   [1,2]\nd: 4\na: 3\n",
        "z: 1\n# pretty-yaml-ignore\nb:   [1,2]\na: 3\nd: 4\n",
        vec![all(KeySort::CaseSensitive)],
    );
}

#[test]
fn block_scalars_and_references_only_protect_sensitive_entries() {
    let eof = "z: 1\na: |\n  text";
    check(eof, eof, vec![all(KeySort::CaseSensitive)]);
    check(
        "zeta:\n  inner:\n    note: |\n      text\nalpha: 1\n",
        "alpha: 1\nzeta:\n  inner:\n    note: |\n      text\n",
        vec![all(KeySort::CaseSensitive)],
    );
    check(
        "z: 1\nb: 2\nkeep: |+\n  text\n\nd: 4\na: 3\n",
        "b: 2\nz: 1\nkeep: |+\n  text\n\na: 3\nd: 4\n",
        vec![all(KeySort::CaseSensitive)],
    );
    check(
        "z: 1\nb: 2\nref: &base 3\nuse: *base\nd: 4\na: 3\n",
        "b: 2\nz: 1\nref: &base 3\nuse: *base\na: 3\nd: 4\n",
        vec![all(KeySort::CaseSensitive)],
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
fn multiple_comment_runs_in_one_mapping() {
    let mut options = FormatOptions::default();
    options.language.indent_block_sequence_in_map = false;
    options.language.key_order = vec![all(KeySort::CaseSensitive)];
    let input = "zulu:\n- x\n# bravo\nbravo: 2\ndelta:\n- z\n# alpha\nalpha: 1\n";
    let expected = "# alpha\nalpha: 1\n# bravo\nbravo: 2\ndelta:\n- z\nzulu:\n- x\n";
    assert_eq!(format_text(input, &options).unwrap(), expected);
    assert_eq!(format_text(expected, &options).unwrap(), expected);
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
