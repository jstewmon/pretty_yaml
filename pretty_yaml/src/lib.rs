#![doc = include_str!("../README.md")]

use crate::{
    config::FormatOptions,
    printer::{Ctx, DocGen},
};
use rowan::ast::AstNode;
use tiny_pretty::{IndentKind, PrintOptions, print};
use yaml_parser::{SyntaxError, ast::Root};

pub mod config;
mod key_order;
mod printer;
mod scalar;

/// Format the given source input.
pub fn format_text(input: &str, options: &FormatOptions) -> Result<String, SyntaxError> {
    let syntax = yaml_parser::parse(input)?;
    let root = Root::cast(syntax).expect("expected root node");
    Ok(print_tree(&root, options))
}

/// Print the given concrete syntax tree.
/// You may use this when you already have the parsed CST.
pub fn print_tree(root: &Root, options: &FormatOptions) -> String {
    let key_order_index = if options.language.key_order.is_empty() {
        key_order::Index::default()
    } else {
        key_order::Index::new(root)
    };
    let ctx = Ctx {
        print_options: PrintOptions {
            indent_kind: IndentKind::Space,
            line_break: options.layout.line_break.clone().into(),
            width: options.layout.print_width,
            tab_size: options.layout.indent_width,
        },
        value_indent: printer::ValueIndent::None,
        key_order_index: &key_order_index,
        indent_width: options.layout.indent_width,
        options: &options.language,
    };
    let prepared = key_order::prepare_comments(root, &ctx);
    print(
        &prepared.as_ref().unwrap_or(root).doc(&ctx),
        &ctx.print_options,
    )
}
