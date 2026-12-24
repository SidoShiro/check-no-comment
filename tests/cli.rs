use std::io::Write;
use std::process::{Command, Stdio};

fn run_with_stdin(args: &[&str], stdin_data: &str) -> std::process::Output {
    let bin = env!("CARGO_BIN_EXE_check-no-comments");
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin_data.as_bytes())
        .unwrap();

    child.wait_with_output().unwrap()
}

#[test]
fn diff_stdin_reports_violation_to_stderr_and_exits_1() {
    let diff = "\
--- a/foo.rs
+++ b/foo.rs
@@ -0,0 +1,2 @@
+let x = 1;
+let y = 2; // inline
";
    let output = run_with_stdin(&["--diff-stdin"], diff);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.trim(), "foo.rs:2: let y = 2; // inline");
}

#[test]
fn diff_stdin_clean_exits_0() {
    let diff = "\
--- a/foo.rs
+++ b/foo.rs
@@ -0,0 +1,2 @@
+/// Doc comment
+let x = 1;
";
    let output = run_with_stdin(&["--diff-stdin"], diff);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
}

#[test]
fn diff_stdin_with_file_flag_reads_target_file() {
    let dir = std::env::temp_dir().join("check_no_comments_cli_test");
    std::fs::create_dir_all(&dir).unwrap();
    let file_path = dir.join("sample.py");
    std::fs::write(&file_path, "x = 1\ny = 2 # bad\n").unwrap();

    let diff = "\
--- a/sample.py
+++ b/sample.py
@@ -1 +2 @@
+y = 2 # bad
";
    let path_str = file_path.to_str().unwrap();
    let output = run_with_stdin(&["--diff-stdin", "--file", path_str], diff);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.trim(), format!("{path_str}:2: y = 2 # bad"));

    let _ = std::fs::remove_dir_all(&dir);
}
