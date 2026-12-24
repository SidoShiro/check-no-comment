use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CheckError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("git {args} failed (exit {status:?}): {stderr}")]
    GitCommand {
        args: String,
        status: Option<i32>,
        stderr: String,
    },

    #[error("failed to load tree-sitter grammar: {0}")]
    TreeSitterLanguage(#[from] tree_sitter::LanguageError),

    #[error("failed to parse file: {path}")]
    ParseFailed { path: PathBuf },

    #[error("{0}")]
    InvalidArgs(String),
}
