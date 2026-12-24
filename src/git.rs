use std::path::Path;
use std::process::Command;

use crate::error::CheckError;

pub fn staged_diff() -> Result<String, CheckError> {
    let args = ["diff", "--cached", "-U0", "--no-color", "--diff-filter=ACM"];
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(CheckError::GitCommand {
            args: args.join(" "),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn staged_file(path: &Path) -> Result<String, CheckError> {
    let spec = format!(":{}", path.to_string_lossy());
    let args = ["show", &spec];
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(CheckError::GitCommand {
            args: args.join(" "),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
