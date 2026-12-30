//! Run with `cargo bench -p pretty_yaml --bench key_order`.
//! Doubling the number of keys also doubles the comment run between the
//! first two keys. Rescanning that gap for each entry quadruples the work.
use pretty_yaml::{config::*, print_tree};
use rowan::ast::AstNode;
use std::{fmt::Write, hint::black_box, time::Instant};
use yaml_parser::ast::Root;

fn mapping(n: usize, keys: impl Iterator<Item = usize>) -> String {
    let mut text = String::new();
    for i in keys {
        if i == n - 2 {
            text.push_str(&"# additional\n".repeat(n));
        }
        writeln!(text, "# c\na{i:05}: b").unwrap();
    }
    text
}

// Each comment after the first belongs to the preceding sequence in the
// parse tree. Sorting has to move it to the mapping and reuse the rule.
fn sequences(keys: impl Iterator<Item = usize>) -> String {
    let mut text = String::new();
    for i in keys {
        writeln!(text, "# about {i}\na{i:05}:\n- b").unwrap();
    }
    text
}

fn main() {
    for n in [8_000, 16_000, 32_000] {
        for (workload, input, sorted) in [
            ("long gap", mapping(n, (0..n).rev()), mapping(n, 0..n)),
            ("sequences", sequences((0..n).rev()), sequences(0..n)),
        ] {
            // Parse once so the measurements isolate the printer.
            let root = Root::cast(yaml_parser::parse(&input).unwrap()).unwrap();
            for (label, selector, expected) in [
                ("unmatched", KeySelector::Key("absent".into()), &input),
                ("matched", KeySelector::Path(vec![]), &sorted),
            ] {
                let mut options = FormatOptions::default();
                options.language.indent_block_sequence_in_map = false;
                options.language.key_order.push(KeyOrderRule {
                    selector,
                    order: vec![],
                    sort: Some(KeySort::CaseSensitive),
                    comments: KeyComments::default(),
                });
                // Warm up and verify key order and comment placement before timing.
                assert_eq!(&print_tree(&root, &options), expected);
                let mut times = [0.; 3];
                for ms in &mut times {
                    let start = Instant::now();
                    let output = black_box(print_tree(&root, &options));
                    *ms = start.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(output.len(), input.len());
                }
                times.sort_by(f64::total_cmp);
                println!(
                    "{workload:9} {label:9} {n:5} keys  {:7.2} ms median",
                    times[1]
                );
            }
        }
    }
}
