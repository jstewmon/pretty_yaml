use pretty_yaml::{
    config::{FormatOptions, ProseWrap, QuoteStyle},
    format_text,
};

fn format(input: &str, width: usize, style: &QuoteStyle) -> String {
    let mut options = FormatOptions::default();
    options.layout.print_width = width;
    options.language.prose_wrap = ProseWrap::Block;
    options.language.quote_style = style.clone();
    format_text(input, &options).unwrap()
}

// Formatting at the target width must erase the effect of any earlier width.
// The diagonal also checks that formatting twice is stable.
fn assert_layouts(sources: &[&str], style: QuoteStyle, layouts: &[(usize, &str)]) {
    for input in sources {
        for &(first, expected) in layouts {
            let once = format(input, first, &style);
            assert_eq!(once, expected, "{style:?} at {first} from {input:?}");
            for &(second, target) in layouts {
                assert_eq!(
                    format(&once, second, &style),
                    target,
                    "{style:?} at {first} then {second} from {input:?}",
                );
            }
        }
    }
}

#[test]
fn single_line_prose_converges_from_every_style() {
    let inputs = [
        "summary: Check the door before you leave\n",
        "summary: Check the door\n  before you leave\n",
        "summary: 'Check the door before you leave'\n",
        "summary: \"Check the door\n  before you leave\"\n",
        "summary: \"Check the door before you leave\"\n",
        "summary: |-\n  Check the door before you leave\n",
        "summary: >-\n  Check the\n  door before\n  you leave\n",
    ];
    let narrow = "summary: >-\n  Check the door\n  before you leave\n";
    let medium = "summary: >-\n  Check the door before\n  you leave\n";
    assert_layouts(
        &inputs,
        QuoteStyle::Minimal,
        &[(20, narrow), (26, medium), (40, inputs[0]), (60, inputs[0])],
    );
    assert_layouts(
        &inputs,
        QuoteStyle::Always,
        &[
            (20, narrow),
            (26, medium),
            (40, "summary: >-\n  Check the door before you leave\n"),
            (60, inputs[4]),
        ],
    );
}

#[test]
fn logical_breaks_and_final_newline_survive_width_changes() {
    for (suffix, escape) in [("-", ""), ("", "\\n")] {
        let quoted =
            format!("note: \"Check the door before you leave.\\n\\nKeep the key.{escape}\"\n");
        let literal =
            format!("note: |{suffix}\n  Check the door before you leave.\n\n  Keep the key.\n");
        let folded = format!(
            "note: >{suffix}\n  Check the door before\n  you leave.\n\n\n  Keep the key.\n"
        );
        let narrow = format!(
            "note: >{suffix}\n  Check the door\n  before you\n  leave.\n\n\n  Keep the key.\n"
        );
        assert_layouts(
            &[&quoted, &literal, &folded],
            QuoteStyle::Minimal,
            &[(16, &narrow), (20, &literal), (60, &literal)],
        );
    }
}

#[test]
fn nested_mapping_and_sequence_use_their_actual_indentation() {
    let wide = "nested:\n  - message: Check the door before you leave\n  - Check the door before you leave\n";
    let narrow = "nested:\n  - message: >-\n      Check the door\n      before you\n      leave\n  - >-\n    Check the door\n    before you leave\n";
    assert_layouts(
        &[wide, narrow],
        QuoteStyle::Minimal,
        &[(20, narrow), (60, wide)],
    );
}

#[test]
fn collapsing_blocks_preserves_string_types_and_plain_syntax() {
    let blocks = "a: >-\n  yes\nb: |-\n  012\nc: >-\n  Gate: 4\nd: |-\n  text # detail\n";
    let quoted = "a: \"yes\"\nb: \"012\"\nc: \"Gate: 4\"\nd: \"text # detail\"\n";
    assert_layouts(&[blocks, quoted], QuoteStyle::Minimal, &[(60, quoted)]);
}

#[test]
fn preserve_keeps_inline_quotes_and_quotes_collapsed_blocks() {
    let plain = "summary: Check the door before you leave\n";
    let quoted = "summary: \"Check the door before you leave\"\n";
    let folded = "summary: >-\n  Check the door before you leave\n";
    assert_eq!(format(plain, 40, &QuoteStyle::Preserve), plain);
    assert_layouts(
        &[quoted, folded],
        QuoteStyle::Preserve,
        &[(40, folded), (60, quoted)],
    );
}

#[test]
fn explicit_indentation_header_comments_tags_and_ignore_opt_out() {
    let source = "a: >2-\n  one two three four five\nb: |- # note\n  one two three four five\nc: !!str >-\n  short\n# pretty-yaml-ignore\nd: |-\n  hello world\n";
    assert_layouts(
        &[source],
        QuoteStyle::Minimal,
        &[(12, source), (80, source)],
    );
}

#[test]
fn one_long_line_does_not_add_blank_lines_to_a_hundred_line_value() {
    let mut lines = vec!["short"; 100];
    lines[49] = "this one line exceeds the narrow print width";
    let literal = format!("script: |-\n  {}\n", lines.join("\n  "));
    let quoted = format!("script: \"{}\"\n", lines.join("\\n"));
    let folded = format!("script: >-\n  {}\n", lines.join("\n\n  "));
    assert_layouts(
        &[&literal, &quoted, &folded],
        QuoteStyle::Minimal,
        &[(20, &literal), (80, &literal)],
    );
}

#[test]
fn extra_blank_lines_between_paragraphs_survive_folding() {
    let quoted = "note: \"Check the door before you leave.\\n\\n\\nKeep the key.\"\n";
    let literal = "note: |-\n  Check the door before you leave.\n\n\n  Keep the key.\n";
    let folded = "note: >-\n  Check the door\n  before you\n  leave.\n\n\n\n  Keep the key.\n";
    assert_layouts(
        &[quoted, literal, folded],
        QuoteStyle::Minimal,
        &[(16, folded), (20, literal), (60, literal)],
    );
}

#[test]
fn more_indented_lines_in_folded_blocks_have_literal_breaks() {
    let folded = "note: >-\n  first part\n  continued\n    code\n  last line\n";
    let literal = "note: |-\n  first part continued\n    code\n  last line\n";
    assert_layouts(
        &[folded, literal],
        QuoteStyle::Minimal,
        &[(12, literal), (60, literal)],
    );
}

#[test]
fn nested_width_sets_the_cost_and_existing_blank_lines_are_free() {
    // Four columns of indentation leave 9 or 10 for the content.
    // At 9, wrapping saves 20 against a cost of 18. At 10 it saves 18
    // against a cost of 20. Existing blank lines add no cost.
    let quoted = "nested:\n  note: \"one two three four\\n\\nfive six seven eight\\n\\nshort\"\n";
    let literal =
        "nested:\n  note: |-\n    one two three four\n\n    five six seven eight\n\n    short\n";
    let folded = "nested:\n  note: >-\n    one two\n    three\n    four\n\n\n    five six\n    seven\n    eight\n\n\n    short\n";
    assert_layouts(
        &[quoted, literal, folded],
        QuoteStyle::Minimal,
        &[(13, folded), (14, literal), (20, literal)],
    );
}

#[test]
fn block_below_key_uses_both_levels_of_indentation() {
    let quoted = "note:\n  \"one two three four\\n\\nfive six seven eight\\n\\nshort\"\n";
    let literal = "note:\n  |-\n    one two three four\n\n    five six seven eight\n\n    short\n";
    let folded = "note:\n  >-\n    one two\n    three\n    four\n\n\n    five six\n    seven\n    eight\n\n\n    short\n";
    assert_layouts(
        &[quoted, literal, folded],
        QuoteStyle::Minimal,
        &[(13, folded), (14, literal)],
    );
}

#[test]
fn one_long_paragraph_can_justify_folding_among_short_paragraphs() {
    // At 14 available columns the long line saves 34 against a cost of 28.
    // At 16 it saves exactly 32 and the tie stays literal.
    let quoted = "s: \"one two three four five six seven eight nine ten\\n\\nshort\\n\\nshort\"\n";
    let literal =
        "s: |-\n  one two three four five six seven eight nine ten\n\n  short\n\n  short\n";
    let folded = "s: >-\n  one two three\n  four five six\n  seven eight\n  nine ten\n\n\n  short\n\n\n  short\n";
    assert_layouts(
        &[quoted, literal, folded],
        QuoteStyle::Minimal,
        &[(16, folded), (18, literal), (80, literal)],
    );
}

#[test]
fn only_overflow_actually_removed_counts() {
    // Moving "x" off the URL's line saves just two columns, even though
    // the original overflow exceeds the ten-column cost of the blank line.
    let url = "s: |-\n  https://example.com/long/path x\n\n  short\n";
    assert_layouts(&[url], QuoteStyle::Minimal, &[(12, url), (80, url)]);
}

#[test]
fn one_column_above_an_exact_tie_changes_the_choice() {
    // Both inputs would wrap twice. At width 10 after indentation,
    // the two 15-column lines save 10, while 15 and 16 save 11.
    let tie = "s: |-\n  alpha beta golf\n\n  alpha beta golf\n";
    let over = "s: |-\n  alpha beta golf\n\n  alpha beta green\n";
    let folded = "s: >-\n  alpha beta\n  golf\n\n\n  alpha beta\n  green\n";
    assert_layouts(&[tie], QuoteStyle::Minimal, &[(12, tie), (40, tie)]);
    assert_layouts(
        &[over, folded],
        QuoteStyle::Minimal,
        &[(12, folded), (40, over)],
    );
}

#[test]
fn many_small_overflows_stay_literal() {
    let line = "word ".repeat(16) + "extra";
    assert_eq!(line.len(), 85);
    let literal = format!("s: |-\n  {}\n", vec![line; 10].join("\n\n  "));
    // All ten paragraphs could wrap, but saving 50 columns cannot justify 720.
    assert_layouts(
        &[&literal],
        QuoteStyle::Minimal,
        &[(82, &literal), (100, &literal)],
    );
}

#[test]
fn manually_wrapped_timestamps_keep_their_implicit_type() {
    let timestamp = "a_long_schedule_date: 2001-12-15\n  02:59:43.1 Z\n";
    for style in [
        QuoteStyle::Preserve,
        QuoteStyle::Minimal,
        QuoteStyle::Always,
    ] {
        assert_layouts(&[timestamp], style, &[(32, timestamp), (80, timestamp)]);
    }
}

#[test]
fn block_whitespace_survives_normalization() {
    let blocks = "a: |-\n  hello  \nb: >-\n  first\n   \n  last\nc: |-\n  one \n  two\n";
    let quoted = "a: \"hello  \"\nb: \"first\\n \\nlast\"\nc: \"one \\ntwo\"\n";
    assert_layouts(
        &[blocks, quoted],
        QuoteStyle::Minimal,
        &[(12, quoted), (80, quoted)],
    );

    let padded = "a: >-\n  one\n  \n  two\n";
    let literal = "a: |-\n  one\n  two\n";
    assert_layouts(
        &[padded],
        QuoteStyle::Minimal,
        &[(12, literal), (80, literal)],
    );
}

#[test]
fn leading_tab_and_final_indented_spaces_are_content() {
    let source = "a: |-\n  \tfoo\nb: |-\n  hi\n    \nc: >-\n  end\n\n    \n";
    let expected = "a: \"\tfoo\"\nb: \"hi\\n  \"\n\nc: \"end\\n\\n  \"\n";
    assert_layouts(
        &[source],
        QuoteStyle::Minimal,
        &[(12, expected), (80, expected)],
    );
}

#[test]
fn one_column_of_width_can_still_change_a_large_block() {
    // 100 ten-column paragraphs at content width 6 save 400 vs a cost of 594.
    // At width 5 they save 500 vs 495. Both layouts would wrap 100 times.
    let literal = format!("s: |-\n  {}\n", ["alpha beta"; 100].join("\n\n  "));
    let folded = format!("s: >-\n  {}\n", ["alpha\n  beta"; 100].join("\n\n\n  "));
    assert_layouts(
        &[&literal, &folded],
        QuoteStyle::Minimal,
        &[(8, &literal), (7, &folded)],
    );
}

#[test]
fn equal_length_lines_are_grouped_by_decoded_breaks() {
    // Both pairs could save 32 columns at width 28, at a cost of 28.
    // Only the second value already has a visual gap.
    let first = "Office of Planning and Community Development";
    let second = "123 West Market Street, Suite 2, Springfield";
    let folded = "s: >-\n  Office of Planning and\n  Community Development\n\n\n  123 West Market Street,\n  Suite 2, Springfield\n";
    for gap in ["\n", "\n\n"] {
        let literal = format!("s: |-\n  {first}{gap}  {second}\n");
        let inline = format!("s: \"{first}{}{second}\"\n", gap.replace('\n', "\\n"));
        let existing = format!("s: >-\n  {first}\n{gap}  {second}\n");
        let narrow = if gap == "\n" { &literal } else { folded };
        assert_layouts(
            &[&literal, &inline, &existing],
            QuoteStyle::Minimal,
            &[(30, narrow), (80, &literal)],
        );
    }
}

#[test]
fn one_adjacent_pair_keeps_the_entire_value_literal() {
    let literal = "s: |-\n  A very long introduction that would otherwise wrap across many lines.\n\n  first\n  second\n";
    let folded = "s: >-\n  A very long introduction that would otherwise\n  wrap across many lines.\n\n\n  first\n\n  second\n";
    assert_layouts(
        &[literal, folded],
        QuoteStyle::Minimal,
        &[(12, literal), (80, literal)],
    );
}

#[test]
fn a_final_newline_is_not_a_pair_of_adjacent_lines() {
    let literal = "s: |\n  Check the door before you leave\n";
    let folded = "s: >\n  Check the door\n  before you leave\n";
    assert_layouts(
        &[literal, folded],
        QuoteStyle::Minimal,
        &[(20, folded), (60, literal)],
    );
}

#[test]
fn unterminated_block_at_eof_keeps_its_style() {
    for header in ["|", ">", "|+", ">+"] {
        let input = format!("value: {header}\n  one two three four");
        assert_layouts(
            &[&input],
            QuoteStyle::Minimal,
            &[(10, &input), (80, &input)],
        );
    }
}

#[test]
fn trailing_spaces_at_eof_survive_width_changes() {
    for header in ["|", ">", "|+", ">+", "|-", ">-"] {
        for ending in ["  ", "\n    ", "\n\n    ", "  \n    ", "  \n  "] {
            let input = format!("value: {header}\n  one two three four{ending}");
            assert_layouts(
                &[&input],
                QuoteStyle::Minimal,
                &[(10, &input), (80, &input)],
            );
        }
    }
}

#[test]
fn keep_chomping_survives_width_changes() {
    for n in [2, 3, 5] {
        let breaks = "\n".repeat(n);
        let escaped = "\\n".repeat(n);
        let quoted = format!("note: \"Check the door before you leave{escaped}\"\n");
        let literal = format!("note: |+\n  Check the door before you leave{breaks}");
        let folded = format!("note: >+\n  Check the door\n  before you leave{breaks}");
        assert_layouts(
            &[&quoted, &literal, &folded],
            QuoteStyle::Minimal,
            &[(20, &folded), (60, &literal)],
        );
    }
}

#[test]
fn keep_chomping_counts_the_separator_once() {
    for next in ["next: value\n", "# next\n", "...\n", "---\nnext: value\n"] {
        for gap in ["", "\n", "\n\n"] {
            let quoted = format!("note: \"first\\nsecond\\n\\n\"\n{gap}{next}");
            let literal = format!("note: |+\n  first\n  second\n\n{next}");
            assert_layouts(&[&quoted, &literal], QuoteStyle::Minimal, &[(20, &literal)]);
        }
    }
}
