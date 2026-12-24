use std::collections::BTreeSet;
use std::path::Path;

use tree_sitter::{Node, Parser};

use crate::error::CheckError;
use crate::lang::LanguageKind;

const DIRECTIVE_PREFIXES: &[&str] = &[
    "// SAFETY:",
    "// ponytail:",
    "//nolint",
    "//go:",
    "// ignore:",
    "// ignore_for_file:",
    "// eslint-disable",
    "// @ts-",
    "# noqa",
    "# type: ignore",
    "# pylint:",
    "# shellcheck ",
    "# fmt:",
    "# pragma:",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub line: usize,
    pub source_line: String,
}

pub fn check_source(
    path: &Path,
    source: &str,
    added_lines: &BTreeSet<usize>,
) -> Result<Vec<Violation>, CheckError> {
    if added_lines.is_empty() {
        return Ok(Vec::new());
    }

    let Some(lang_kind) = LanguageKind::from_path(path) else {
        return Ok(Vec::new());
    };

    let mut parser = Parser::new();
    parser.set_language(&lang_kind.tree_sitter_language())?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| CheckError::ParseFailed {
            path: path.to_path_buf(),
        })?;

    let source_lines: Vec<&str> = source.lines().collect();
    let mut violating_lines = BTreeSet::new();

    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let (start_line, end_line) = node_line_range(node);
        let overlaps_added = added_lines.range(start_line..=end_line).next().is_some();

        if !overlaps_added {
            continue;
        }

        if is_comment_node(node.kind()) {
            if !is_allowed_comment(node, source, lang_kind) {
                for &line_num in added_lines.range(start_line..=end_line) {
                    violating_lines.insert(line_num);
                }
            }
            continue;
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }

    let violations = violating_lines
        .into_iter()
        .map(|line| {
            let text = source_lines
                .get(line.saturating_sub(1))
                .copied()
                .unwrap_or_default();
            Violation {
                line,
                source_line: text.strip_suffix('\r').unwrap_or(text).to_string(),
            }
        })
        .collect();

    Ok(violations)
}

fn node_line_range(node: Node<'_>) -> (usize, usize) {
    let start = node.start_position();
    let end = node.end_position();
    let start_line = start.row + 1;
    let end_line = if end.column == 0 && end.row > start.row {
        end.row
    } else {
        end.row + 1
    };
    (start_line, end_line.max(start_line))
}

fn is_comment_node(kind: &str) -> bool {
    matches!(
        kind,
        "comment" | "line_comment" | "block_comment" | "documentation_comment" | "html_comment"
    )
}

fn is_allowed_comment(node: Node<'_>, source: &str, lang_kind: LanguageKind) -> bool {
    let Ok(raw_text) = node.utf8_text(source.as_bytes()) else {
        return false;
    };
    let trimmed = raw_text.trim();

    if node.start_position().row == 0 && trimmed.starts_with("#!") {
        return true;
    }

    if trimmed.starts_with("///") || trimmed.starts_with("//!") || trimmed.starts_with("/**") {
        return true;
    }

    if DIRECTIVE_PREFIXES
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
    {
        return true;
    }

    if lang_kind == LanguageKind::Go && is_go_godoc(node, source, trimmed) {
        return true;
    }

    false
}

fn is_go_godoc(node: Node<'_>, source: &str, trimmed: &str) -> bool {
    if !trimmed.starts_with("//") {
        return false;
    }

    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.kind() != "source_file" {
        return false;
    }

    let mut current = node;
    loop {
        let Some(next) = current.next_named_sibling() else {
            return false;
        };

        let (_, curr_end) = node_line_range(current);
        let (next_start, _) = node_line_range(next);
        if next_start > curr_end + 1 {
            return false;
        }

        if next.kind() == "comment" {
            let Ok(next_text) = next.utf8_text(source.as_bytes()) else {
                return false;
            };
            if !next_text.trim().starts_with("//") {
                return false;
            }
            current = next;
            continue;
        }

        return is_go_package_or_exported_decl(next, source);
    }
}

fn is_go_package_or_exported_decl(node: Node<'_>, source: &str) -> bool {
    match node.kind() {
        "package_clause" => true,
        "function_declaration" | "method_declaration" => node
            .child_by_field_name("name")
            .is_some_and(|name| is_exported_go_ident(name, source)),
        "type_declaration" => has_exported_go_spec(node, "type_spec", "type_alias", source),
        "const_declaration" => has_exported_go_spec(node, "const_spec", "const_spec", source),
        "var_declaration" => has_exported_go_spec(node, "var_spec", "var_spec", source),
        _ => false,
    }
}

fn has_exported_go_spec(decl: Node<'_>, spec_kind: &str, alt_kind: &str, source: &str) -> bool {
    let mut cursor = decl.walk();
    for child in decl.children(&mut cursor) {
        if (child.kind() == spec_kind || child.kind() == alt_kind)
            && child
                .child_by_field_name("name")
                .is_some_and(|name| is_exported_go_ident(name, source))
        {
            return true;
        }
    }
    false
}

fn is_exported_go_ident(node: Node<'_>, source: &str) -> bool {
    let Ok(name) = node.utf8_text(source.as_bytes()) else {
        return false;
    };
    name.chars().next().is_some_and(char::is_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_lines(source: &str) -> BTreeSet<usize> {
        (1..=source.lines().count().max(1)).collect()
    }

    fn check_all(path: &str, source: &str) -> Vec<Violation> {
        check_source(Path::new(path), source, &all_lines(source)).unwrap()
    }

    #[test]
    fn rust_raw_strings_and_lifetimes_are_clean() {
        let src = r###"
fn borrow<'a>(input: &'a str) -> &'a str {
    let s = r#"// not a comment /* also not */"#;
    let _ = s;
    input
}
"###;
        assert!(check_all("src/lib.rs", src).is_empty());
    }

    #[test]
    fn rust_rejects_inline_comments_but_allows_doc_and_safety() {
        let src = r#"//! Module doc
/// Item doc
fn demo() {
    // SAFETY: pointer is valid
    let x = 1; // inline comment
    let _ = x;
}
"#;
        let violations = check_all("src/lib.rs", src);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 5);
    }

    #[test]
    fn js_regex_and_ts_directives() {
        let js = r#"
const re = /\/\/ not a comment/;
const re2 = /\/\* also not \*\//;
/** JSDoc */
// eslint-disable-next-line no-console
console.log(re, re2);
"#;
        assert!(check_all("app.js", js).is_empty());

        let ts = r#"
// @ts-expect-error testing
const x: number = "bad";
const y = 1; // real comment
"#;
        let violations = check_all("app.ts", ts);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 4);

        let tsx = r#"
export function Button() {
    return <button>Click</button>; // bad
}
"#;
        let tsx_violations = check_all("Button.tsx", tsx);
        assert_eq!(tsx_violations.len(), 1);
        assert_eq!(tsx_violations[0].line, 3);
    }

    #[test]
    fn go_godoc_vs_inline_comments() {
        let go_src = r#"// Package demo provides helpers.
package demo

// ExportedConst is allowed.
const ExportedConst = 1

// ExportedType is allowed.
type ExportedType struct{}

// ExportedFunc is allowed.
// Multi-line godoc is also allowed.
func ExportedFunc() {
    // inline inside function body must fail
    x := 1
    _ = x
}

// unexportedFunc doc must fail
func unexportedFunc() {}

// orphaned comment with blank line must fail

func AfterBlankLine() {}

//go:generate echo hi
//nolint:errcheck
func DirectiveTarget() {}
"#;
        let violations = check_all("demo.go", go_src);
        let lines: Vec<usize> = violations.iter().map(|v| v.line).collect();
        assert_eq!(lines, vec![13, 18, 21]);
    }

    #[test]
    fn shell_param_length_and_shebang_and_directive() {
        let sh = r#"#!/usr/bin/env bash
# shellcheck disable=SC2034
name="world"
echo "${#name}"
# actual comment
"#;
        let violations = check_all("run.sh", sh);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 5);
    }

    #[test]
    fn python_docstrings_directives_and_comments() {
        let py = r##"#!/usr/bin/env python3
"""Module docstring."""

def fn(x):
    """Function docstring."""
    a = "# not a comment"
    b = x  # noqa: E501
    c = x  # type: ignore
    d = x  # pylint: disable=unused-variable
    e = x  # pragma: no cover
    f = x  # real comment
    return (a, b, c, d, e, f)
"##;
        let violations = check_all("script.py", py);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].line, 11);
    }

    #[test]
    fn whitelisted_directives_and_other_languages() {
        let dart = r#"
/// Dart doc
// ignore: unused_local_variable
// ignore_for_file: avoid_print
void main() {
  print('hi'); // bad
}
"#;
        assert_eq!(
            check_all("main.dart", dart)
                .iter()
                .map(|v| v.line)
                .collect::<Vec<_>>(),
            vec![6]
        );

        let cpp = r#"
/** C++ doc */
int add(int a, int b) {
    // ponytail: keep
    return a + b; // bad
}
"#;
        assert_eq!(
            check_all("math.cpp", cpp)
                .iter()
                .map(|v| v.line)
                .collect::<Vec<_>>(),
            vec![5]
        );

        let c_src = "int x = 1; /* bad */\n";
        assert_eq!(check_all("main.c", c_src).len(), 1);

        let yaml = "key: value\n# fmt: off\nother: 2 # bad\n";
        assert_eq!(
            check_all("cfg.yaml", yaml)
                .iter()
                .map(|v| v.line)
                .collect::<Vec<_>>(),
            vec![3]
        );

        let hcl = "resource \"null_resource\" \"x\" {\n  # bad\n}\n";
        assert_eq!(
            check_all("main.tf", hcl)
                .iter()
                .map(|v| v.line)
                .collect::<Vec<_>>(),
            vec![2]
        );
    }

    #[test]
    fn skips_non_code_files_and_non_added_lines() {
        assert!(check_all("README.md", "// comment\n# comment\n").is_empty());
        assert!(check_all("Cargo.lock", "# comment\n").is_empty());

        let src = "let a = 1; // existing comment\nlet b = 2;\n";
        let added = BTreeSet::from([2]);
        assert!(
            check_source(Path::new("src/main.rs"), src, &added)
                .unwrap()
                .is_empty()
        );
    }
}
