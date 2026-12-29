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

fn main() {
    for n in [8_000, 16_000, 32_000] {
        let input = mapping(n, (0..n).rev());
        let sorted = mapping(n, 0..n);
        // Parse once so the measurements isolate the printer.
        let root = Root::cast(yaml_parser::parse(&input).unwrap()).unwrap();
        for (label, selector, expected) in [
            ("unmatched", KeySelector::Key("absent".into()), &input),
            ("matched", KeySelector::Path(vec![]), &sorted),
        ] {
            let mut options = FormatOptions::default();
            options.language.key_order.push(KeyOrderRule {
                selector,
                order: vec![],
                sort: KeySort::CaseSensitive,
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
            println!("{label:9} {n:5} keys  {:7.2} ms median", times[1]);
        }
    }
}
