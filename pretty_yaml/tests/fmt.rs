use insta::{Settings, assert_snapshot, glob};
use pretty_yaml::{config::FormatOptions, format_text};
use std::{collections::HashMap, fs, path::Path};

#[test]
fn fmt_snapshot() {
    glob!("fmt/**/*.yaml", |path| {
        let input = fs::read_to_string(path).unwrap();

        let options = fs::read_to_string(path.with_file_name("config.toml"))
            .map(|config_file| {
                toml::from_str::<HashMap<String, FormatOptions>>(&config_file).unwrap()
            })
            .ok();

        if let Some(options) = options {
            options.into_iter().for_each(|(option_name, options)| {
                let output = run_format_test(path, &input, &options);
                build_settings(path).bind(|| {
                    let name = path.file_stem().unwrap().to_str().unwrap();
                    assert_snapshot!(format!("{name}.{option_name}"), output);
                });
            })
        } else {
            let output = run_format_test(path, &input, &Default::default());
            build_settings(path).bind(|| {
                let name = path.file_stem().unwrap().to_str().unwrap();
                assert_snapshot!(name, output);
            });
        }
    });
}

fn run_format_test(path: &Path, input: &str, options: &FormatOptions) -> String {
    let output = format_text(&input, &options)
        .map_err(|err| format!("failed to format '{}': {:?}", path.display(), err))
        .unwrap();
    if options.language.trim_trailing_whitespaces {
        assert!(
            !output.contains(" \n"),
            "'{}' has trailing whitespaces",
            path.display()
        );
    }
    let regression_format = format_text(&output, &options)
        .map_err(|err| {
            format!(
                "syntax error in stability test '{}': {:?}",
                path.display(),
                err
            )
        })
        .unwrap();
    similar_asserts::assert_eq!(
        output,
        regression_format,
        "'{}' format is unstable",
        path.display()
    );

    output
}

fn build_settings(path: &Path) -> Settings {
    let mut settings = Settings::clone_current();
    settings.set_snapshot_path(path.parent().unwrap());
    settings.remove_snapshot_suffix();
    settings.set_prepend_module_to_snapshot(false);
    settings.remove_input_file();
    settings.set_omit_expression(true);
    settings.remove_input_file();
    settings.remove_info();
    settings
}

#[test]
fn block_scalar_at_eof() {
    let options = FormatOptions::default();
    for header in ["|", ">", "|+", ">+", "|2", ">2 # comment"] {
        for ending in ["", "\n"] {
            let input = format!("value: {header}\n  hello{ending}");
            assert_eq!(format_text(&input, &options).unwrap(), input);
        }
    }
    for input in ["value: |-\n  hello", "value: >-\n  hello", "value: hello"] {
        assert_eq!(format_text(input, &options).unwrap(), format!("{input}\n"));
    }
}

#[test]
fn unterminated_block_preserves_significant_spaces() {
    let options = FormatOptions::default();
    for header in ["|", ">", "|+", ">+", "|-", ">-", "|2", ">2 # comment"] {
        for ending in ["  ", "\n    ", "\n\n    ", "  \n    ", "  \n  "] {
            let input = format!("value: {header}\n  hello{ending}");
            let output = format_text(&input, &options).unwrap();
            assert_eq!(output, input);
            assert_eq!(format_text(&output, &options).unwrap(), output);
        }
    }
    let ignored = "# pretty-yaml-ignore\nvalue: |\n  hello\n    ";
    assert_eq!(format_text(ignored, &options).unwrap(), ignored);

    // The two spaces beyond the original indentation belong to the value.
    let input = "outer:\n    value: |\n        hello\n          ";
    let expected = "outer:\n  value: |\n    hello\n      ";
    assert_eq!(format_text(input, &options).unwrap(), expected);
}

#[test]
fn keep_chomping_preserves_trailing_breaks() {
    let options = FormatOptions::default();
    for header in ["|+", ">+", "|2+", ">+2 # note"] {
        for breaks in ["\n", "\n\n", "\n\n\n", "\n    \n\n"] {
            for next in [
                "",
                "next: value\n",
                "# comment\n",
                "...\n",
                "---\nnext: value\n",
            ] {
                let input = format!("key: {header}\n  text{breaks}{next}");
                assert_eq!(format_text(&input, &options).unwrap(), input);
            }
        }
    }
    for input in [
        "key: |+\n\n\n",
        "key: >+\n\n\nnext: value\n",
        "# pretty-yaml-ignore\nkey: |+\n  text\n\n\n",
        "outer:\n  - >+\n    text\n\n\n  - next\n",
    ] {
        assert_eq!(format_text(input, &options).unwrap(), input);
    }
}

// This spec example contains significant trailing spaces, which the
// snapshot harness rejects. Assert the exact content after reindentation.
#[test]
fn keep_chomping_preserves_indented_trailing_lines() {
    let input = "--- |+\n ab\n \n  \n...\n";
    let expected = "---\n|+\n  ab\n\n   \n...\n";
    let options = FormatOptions::default();
    assert_eq!(format_text(input, &options).unwrap(), expected);
    assert_eq!(format_text(expected, &options).unwrap(), expected);
}
