use dprint_core::{
    configuration::{
        get_nullable_value, get_unknown_property_diagnostics, get_value, ConfigKeyMap,
        ConfigKeyValue, ConfigurationDiagnostic, GlobalConfiguration, NewLineKind,
    },
    plugins::{FileMatchingInfo, PluginResolveConfigurationResult},
};
use pretty_yaml::config::*;

pub(crate) fn resolve_config(
    mut config: ConfigKeyMap,
    global_config: &GlobalConfiguration,
) -> PluginResolveConfigurationResult<FormatOptions> {
    let mut diagnostics = Vec::new();
    let (sort_keys, key_order) = resolve_key_order(&mut config).unwrap_or_else(|diagnostic| {
        // Never apply a global sort if an exception could not be parsed.
        diagnostics.push(diagnostic);
        Default::default()
    });
    let pretty_yaml_config = FormatOptions {
        layout: LayoutOptions {
            print_width: get_value(
                &mut config,
                "printWidth",
                global_config.line_width.unwrap_or(80),
                &mut diagnostics,
            ) as usize,
            indent_width: get_value(
                &mut config,
                "indentWidth",
                global_config.indent_width.unwrap_or(2),
                &mut diagnostics,
            ) as usize,
            line_break: match &*get_value(
                &mut config,
                "lineBreak",
                match global_config.new_line_kind {
                    Some(NewLineKind::LineFeed) => "lf",
                    Some(NewLineKind::CarriageReturnLineFeed) => "crlf",
                    _ => "lf",
                }
                .to_string(),
                &mut diagnostics,
            ) {
                "lf" => LineBreak::Lf,
                "crlf" => LineBreak::Crlf,
                _ => {
                    diagnostics.push(ConfigurationDiagnostic {
                        property_name: "lineBreak".into(),
                        message: "invalid value for config `lineBreak`".into(),
                    });
                    LineBreak::Lf
                }
            },
        },
        language: LanguageOptions {
            quote_style: match &*get_value(
                &mut config,
                "quoteStyle",
                "preserve".to_string(),
                &mut diagnostics,
            ) {
                "preserve" => QuoteStyle::Preserve,
                "minimal" => QuoteStyle::Minimal,
                "always" => QuoteStyle::Always,
                _ => {
                    diagnostics.push(ConfigurationDiagnostic {
                        property_name: "quoteStyle".into(),
                        message: "invalid value for config `quoteStyle`".into(),
                    });
                    QuoteStyle::default()
                }
            },
            sort_keys,
            key_order,
            quotes: match &*get_value(
                &mut config,
                "quotes",
                "preferDouble".to_string(),
                &mut diagnostics,
            ) {
                "preferDouble" => Quotes::PreferDouble,
                "preferSingle" => Quotes::PreferSingle,
                "forceDouble" => Quotes::ForceDouble,
                "forceSingle" => Quotes::ForceSingle,
                _ => {
                    diagnostics.push(ConfigurationDiagnostic {
                        property_name: "quotes".into(),
                        message: "invalid value for config `quotes`".into(),
                    });
                    Default::default()
                }
            },
            trailing_comma: get_value(&mut config, "trailingComma", true, &mut diagnostics),
            format_comments: get_value(&mut config, "formatComments", false, &mut diagnostics),
            indent_block_sequence_in_map: get_value(
                &mut config,
                "indentBlockSequenceInMap",
                true,
                &mut diagnostics,
            ),
            brace_spacing: get_value(&mut config, "braceSpacing", true, &mut diagnostics),
            bracket_spacing: get_value(&mut config, "bracketSpacing", false, &mut diagnostics),
            dash_spacing: match &*get_value(
                &mut config,
                "dashSpacing",
                "oneSpace".to_string(),
                &mut diagnostics,
            ) {
                "oneSpace" => DashSpacing::OneSpace,
                "indent" => DashSpacing::Indent,
                _ => {
                    diagnostics.push(ConfigurationDiagnostic {
                        property_name: "dashSpacing".into(),
                        message: "invalid value for config `dashSpacing`".into(),
                    });
                    Default::default()
                }
            },
            prefer_single_line: get_value(&mut config, "preferSingleLine", false, &mut diagnostics),
            flow_sequence_prefer_single_line: get_nullable_value(
                &mut config,
                "flowSequence.preferSingleLine",
                &mut diagnostics,
            ),
            flow_map_prefer_single_line: get_nullable_value(
                &mut config,
                "flowMap.preferSingleLine",
                &mut diagnostics,
            ),
            trim_trailing_whitespaces: get_value(
                &mut config,
                "trimTrailingWhitespaces",
                true,
                &mut diagnostics,
            ),
            trim_trailing_zero: get_value(&mut config, "trimTrailingZero", false, &mut diagnostics),
            prose_wrap: match &*get_value(
                &mut config,
                "proseWrap",
                "preserve".to_string(),
                &mut diagnostics,
            ) {
                "preserve" => ProseWrap::Preserve,
                "always" => ProseWrap::Always,
                "block" => ProseWrap::Block,
                _ => {
                    diagnostics.push(ConfigurationDiagnostic {
                        property_name: "proseWrap".into(),
                        message: "invalid value for config `proseWrap`".into(),
                    });
                    ProseWrap::default()
                }
            },
            ignore_comment_directive: get_value(
                &mut config,
                "ignoreCommentDirective",
                "pretty-yaml-ignore".into(),
                &mut diagnostics,
            ),
        },
    };

    diagnostics.extend(get_unknown_property_diagnostics(config));

    PluginResolveConfigurationResult {
        config: pretty_yaml_config,
        diagnostics,
        file_matching: FileMatchingInfo {
            file_extensions: ["yaml", "yml"].into_iter().map(String::from).collect(),
            file_names: vec![],
            additive: false,
        },
    }
}

fn resolve_key_order(
    config: &mut ConfigKeyMap,
) -> Result<(KeySort, Vec<KeyOrderRule>), ConfigurationDiagnostic> {
    let sort = config.shift_remove("sortKeys");
    let rules = config.shift_remove("keyOrder");
    let sort = sort
        .map(|value| serde_json::to_value(value).and_then(serde_json::from_value))
        .transpose()
        .map_err(|err| ConfigurationDiagnostic {
            property_name: "sortKeys".into(),
            message: err.to_string(),
        })?
        .unwrap_or_default();
    let Some(value) = rules else {
        return Ok((sort, vec![]));
    };
    let ConfigKeyValue::Array(rules) = value else {
        return Err(ConfigurationDiagnostic {
            property_name: "keyOrder".into(),
            message: "expected an array of rules".into(),
        });
    };
    let mut parsed = Vec::with_capacity(rules.len());
    for (i, rule) in rules.into_iter().enumerate() {
        parsed.push(
            serde_json::to_value(rule)
                .and_then(serde_json::from_value)
                .map_err(|err| ConfigurationDiagnostic {
                    property_name: format!("keyOrder[{i}]"),
                    message: err.to_string(),
                })?,
        );
    }
    Ok((sort, parsed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn key_order_round_trip() {
        let config = json!({"sortKeys":"caseSensitive","keyOrder": [
            {"key":"$edit","order":["path","op"]},
            {"path":["**",{"key":"*"}],"sort":"upperFirst","comments":"pin"}
        ]});
        let result = resolve_config(serde_json::from_value(config).unwrap(), &Default::default());
        assert!(result.diagnostics.is_empty());
        let encoded = serde_json::to_value(&result.config).unwrap();
        let decoded: FormatOptions = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.language.key_order.len(), 2);
        assert_eq!(decoded.language.sort_keys, KeySort::CaseSensitive);
        assert_eq!(decoded.language.key_order[0].sort, None);
        assert_eq!(
            decoded.language.key_order[1].sort,
            Some(KeySort::UpperFirst)
        );
        assert_eq!(decoded.language.key_order[0].comments, KeyComments::Attach);
        assert_eq!(decoded.language.key_order[1].comments, KeyComments::Pin);
    }

    #[test]
    fn sort_names_accept_both_spellings() {
        for (camel, kebab) in [
            ("caseSensitive", "case-sensitive"),
            ("caseInsensitive", "case-insensitive"),
            ("upperFirst", "upper-first"),
            ("lowerFirst", "lower-first"),
        ] {
            let sort: KeySort = serde_json::from_value(json!(camel)).unwrap();
            assert_eq!(serde_json::to_value(sort).unwrap(), kebab);
            assert_eq!(
                serde_json::from_value::<KeySort>(json!(kebab)).unwrap(),
                sort
            );
        }
    }

    #[test]
    fn global_sort_matches_explicit_rules() {
        let inherited = json!({"sortKeys":"caseSensitive","keyOrder":[
            {"key":"$base","order":["name","arguments"]},
            {"path":["**","$edit","[]"],"order":["delete","insert_after","insert_before","replace","items"]}
        ]});
        let mut explicit = inherited.clone();
        explicit.as_object_mut().unwrap().remove("sortKeys");
        let rules = explicit["keyOrder"].as_array_mut().unwrap();
        for rule in rules.iter_mut() {
            rule["sort"] = json!("caseSensitive");
        }
        rules.push(json!({"path":["**"],"sort":"caseSensitive"}));
        let input = "$edit:\n  - items: [one]\n    replace: old\n    delete: obsolete\n$base:\n  version: 2\n  arguments: []\n  name: example\n  author: ops\n";
        let expected = "$base:\n  name: example\n  arguments: []\n  author: ops\n  version: 2\n$edit:\n  - delete: obsolete\n    replace: old\n    items: [one]\n";
        for config in [inherited, explicit] {
            let result =
                resolve_config(serde_json::from_value(config).unwrap(), &Default::default());
            assert!(result.diagnostics.is_empty());
            let out = pretty_yaml::format_text(input, &result.config).unwrap();
            assert_eq!(out, expected);
            assert_eq!(pretty_yaml::format_text(&out, &result.config).unwrap(), out);
        }
    }

    #[test]
    fn invalid_ordering_options_disable_both() {
        for config in [
            json!({"sortKeys":"natural","keyOrder":[{"path":[],"order":["alpha"]}]}),
            json!({"sortKeys":"caseSensitive","keyOrder":{}}),
            json!({"sortKeys":"caseSensitive","keyOrder":[{"key":"a","order":[],"sort":null}]}),
        ] {
            let result =
                resolve_config(serde_json::from_value(config).unwrap(), &Default::default());
            assert_eq!(result.diagnostics.len(), 1);
            assert!(result.config.language.key_order.is_empty());
            assert_eq!(result.config.language.sort_keys, KeySort::Preserve);
        }
    }

    #[test]
    fn invalid_exception_disables_fallback() {
        for invalid in [
            json!({"key":"foo","path":[],"order":[]}),
            json!({"order":[]}),
            json!({"key":"foo","path":null,"order":[]}),
            json!({"key":"foo"}),
            json!({"key":"foo","sort":"natural"}),
            json!({"key":"foo","sort":"preserve","comments":"move"}),
            json!({"key":"foo","order":["a","a"]}),
            json!({"path":[{"key":"*", "extra":1}],"order":[]}),
            json!({"path":[],"order":[],"extra":1}),
        ] {
            let config = json!({"sortKeys":"caseSensitive","keyOrder":[invalid,{"path":["**"],"sort":"caseSensitive"}]});
            let result =
                resolve_config(serde_json::from_value(config).unwrap(), &Default::default());
            assert_eq!(result.diagnostics[0].property_name, "keyOrder[0]");
            assert!(result.config.language.key_order.is_empty());
            assert_eq!(result.config.language.sort_keys, KeySort::Preserve);
        }
    }
}
