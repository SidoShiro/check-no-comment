use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use check_no_comments::checker::check_source;
use check_no_comments::diff::parse_unified_diff;
use check_no_comments::error::CheckError;
use check_no_comments::git;
use check_no_comments::lang::LanguageKind;

enum Mode {
    GitStaged,
    DiffStdin { file: Option<PathBuf> },
}

fn parse_args() -> Result<Mode, CheckError> {
    let mut args = std::env::args().skip(1);
    let mut diff_stdin = false;
    let mut file: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--diff-stdin" => diff_stdin = true,
            "--file" => {
                let path = args.next().ok_or_else(|| {
                    CheckError::InvalidArgs("--file requires a path argument".to_string())
                })?;
                file = Some(PathBuf::from(path));
            }
            "-h" | "--help" => {
                println!(
                    "Usage: check-no-comments [--diff-stdin [--file <path>]]\n\n\
                     Rejects newly added inline comments in staged git diffs."
                );
                std::process::exit(0);
            }
            other => {
                return Err(CheckError::InvalidArgs(format!(
                    "unexpected argument: {other}"
                )));
            }
        }
    }

    if file.is_some() && !diff_stdin {
        return Err(CheckError::InvalidArgs(
            "--file can only be used with --diff-stdin".to_string(),
        ));
    }

    if diff_stdin {
        Ok(Mode::DiffStdin { file })
    } else {
        Ok(Mode::GitStaged)
    }
}

fn run() -> Result<bool, CheckError> {
    let mode = parse_args()?;
    let mut has_violations = false;

    match mode {
        Mode::GitStaged => {
            let diff_text = git::staged_diff()?;
            let file_diffs = parse_unified_diff(&diff_text);

            for (path, file_diff) in file_diffs {
                if file_diff.added_lines.is_empty() || LanguageKind::from_path(&path).is_none() {
                    continue;
                }
                let source = git::staged_file(&path)?;
                let violations = check_source(&path, &source, &file_diff.added_lines)?;
                for v in violations {
                    eprintln!("{}:{}: {}", path.display(), v.line, v.source_line);
                    has_violations = true;
                }
            }
        }
        Mode::DiffStdin { file } => {
            let mut diff_text = String::new();
            io::stdin().read_to_string(&mut diff_text)?;
            let file_diffs = parse_unified_diff(&diff_text);

            if let Some(target_path) = file {
                if LanguageKind::from_path(&target_path).is_some() {
                    let added_lines = file_diffs
                        .get(&target_path)
                        .map(|d| d.added_lines.clone())
                        .or_else(|| {
                            if file_diffs.len() == 1 {
                                file_diffs.values().next().map(|d| d.added_lines.clone())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();

                    if !added_lines.is_empty() {
                        let source = fs::read_to_string(&target_path)?;
                        let violations = check_source(&target_path, &source, &added_lines)?;
                        for v in violations {
                            eprintln!("{}:{}: {}", target_path.display(), v.line, v.source_line);
                            has_violations = true;
                        }
                    }
                }
            } else {
                for (path, file_diff) in file_diffs {
                    if file_diff.added_lines.is_empty() || LanguageKind::from_path(&path).is_none()
                    {
                        continue;
                    }
                    let source = if path.is_file() {
                        fs::read_to_string(&path)?
                    } else {
                        file_diff.synthesize_source()
                    };
                    let violations = check_source(&path, &source, &file_diff.added_lines)?;
                    for v in violations {
                        eprintln!("{}:{}: {}", path.display(), v.line, v.source_line);
                        has_violations = true;
                    }
                }
            }
        }
    }

    Ok(has_violations)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::from(1),
        Ok(false) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("check-no-comments: {err}");
            ExitCode::from(2)
        }
    }
}
