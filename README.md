# check-no-comments

A fast CLI tool that rejects newly added inline comments in staged git diffs (or unified diffs on stdin) using [tree-sitter](https://tree-sitter.github.io/tree-sitter/).

Because it parses the full source file with tree-sitter, comment-like tokens inside string literals (such as URLs or regexes) are ignored.

## Installation

Install the binary into `~/.cargo/bin` (make sure `~/.cargo/bin` is in your `PATH`):

```bash
cargo install --path .
```

Verify the installation:

```bash
check-no-comments --help
```

## Usage

### Check staged git changes (default)

```bash
check-no-comments
```

Inspects `git diff --cached` and checks all newly added lines against the staged file contents.

### Check a unified diff from stdin

```bash
git diff | check-no-comments --diff-stdin
```

If the diff header lacks a file path or you want to check against a specific file on disk:

```bash
git diff -- sample.py | check-no-comments --diff-stdin --file sample.py
```

### Exit codes

- `0`: No disallowed comments found.
- `1`: One or more disallowed comments found (printed to `stderr` as `<path>:<line>: <source_line>`).
- `2`: Usage, git, I/O, or parse error.

## Supported Languages

| Language | Extensions |
| --- | --- |
| Rust | `rs` |
| Go | `go` |
| JavaScript | `js`, `mjs`, `cjs`, `jsx` |
| TypeScript | `ts`, `mts`, `cts` |
| TSX | `tsx` |
| Python | `py`, `pyi` |
| Dart | `dart` |
| Bash / Shell | `sh`, `bash`, `zsh` |
| C | `c`, `h` |
| C++ | `cpp`, `cc`, `cxx`, `hpp`, `hh`, `hxx` |
| YAML | `yaml`, `yml` |
| HCL / Terraform | `tf`, `tfvars`, `hcl` |

## Allowed Comments

The following are permitted and will not trigger a failure:

- Shebangs on line 1 (`#!...`)
- Doc comments (`///`, `//!`, `/**`, and Go top-level godoc comments immediately preceding declarations)
- Tool/linter directives (`// SAFETY:`, `// ponytail:`, `//nolint`, `//go:`, `// ignore:`, `// ignore_for_file:`, `// eslint-disable`, `// @ts-`, `# noqa`, `# type: ignore`, `# pylint:`, `# shellcheck `, `# fmt:`, `# pragma:`)

## Development & Testing

Run the full check suite:

```bash
cargo fmt -- --check && cargo clippy --all-targets -- -D warnings && cargo test
```
