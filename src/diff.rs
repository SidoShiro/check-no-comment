use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub added_lines: BTreeSet<usize>,
    pub synthetic_lines: BTreeMap<usize, String>,
}

impl FileDiff {
    pub fn synthesize_source(&self) -> String {
        let Some(&max_line) = self.synthetic_lines.keys().next_back() else {
            return String::new();
        };
        let mut out = String::new();
        for line_num in 1..=max_line {
            if let Some(content) = self.synthetic_lines.get(&line_num) {
                out.push_str(content);
            }
            out.push('\n');
        }
        out
    }
}

pub fn parse_unified_diff(diff: &str) -> BTreeMap<PathBuf, FileDiff> {
    let mut files: BTreeMap<PathBuf, FileDiff> = BTreeMap::new();
    let mut current_file: Option<PathBuf> = None;
    let mut current_new_line: usize = 0;
    let mut remaining_new_in_hunk: usize = 0;
    let mut in_hunk = false;

    for raw_line in diff.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);

        if line.starts_with("diff --git ") {
            in_hunk = false;
            current_file = None;
            continue;
        }

        if !in_hunk && line.starts_with("--- ") {
            continue;
        }

        if !in_hunk && let Some(rest) = line.strip_prefix("+++ ") {
            let path_str = rest.split('\t').next().unwrap_or(rest).trim();
            if path_str == "/dev/null" {
                current_file = None;
            } else {
                let clean = path_str.strip_prefix("b/").unwrap_or(path_str);
                current_file = Some(PathBuf::from(clean));
                files.entry(PathBuf::from(clean)).or_default();
            }
            continue;
        }

        if line.starts_with("@@ ")
            && let Some((new_start, new_count)) = parse_hunk_header(line)
        {
            current_new_line = new_start;
            remaining_new_in_hunk = new_count;
            in_hunk = new_count > 0;
            continue;
        }

        if !in_hunk {
            continue;
        }

        let Some(ref path) = current_file else {
            continue;
        };

        if let Some(added) = line.strip_prefix('+') {
            let entry = files.entry(path.clone()).or_default();
            entry.added_lines.insert(current_new_line);
            entry
                .synthetic_lines
                .insert(current_new_line, added.to_string());
            current_new_line += 1;
            remaining_new_in_hunk = remaining_new_in_hunk.saturating_sub(1);
            if remaining_new_in_hunk == 0 {
                in_hunk = false;
            }
        } else if line.starts_with(' ') {
            current_new_line += 1;
            remaining_new_in_hunk = remaining_new_in_hunk.saturating_sub(1);
            if remaining_new_in_hunk == 0 {
                in_hunk = false;
            }
        } else if line.starts_with('-') || line.starts_with('\\') {
            continue;
        } else {
            in_hunk = false;
        }
    }

    files
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize)> {
    let after_at = line.strip_prefix("@@ ")?;
    let end_idx = after_at.find(" @@")?;
    let header_body = &after_at[..end_idx];

    for part in header_body.split_whitespace() {
        if let Some(plus_part) = part.strip_prefix('+') {
            return if let Some((start_str, count_str)) = plus_part.split_once(',') {
                let start = start_str.parse::<usize>().ok()?;
                let count = count_str.parse::<usize>().ok()?;
                Some((start, count))
            } else {
                let start = plus_part.parse::<usize>().ok()?;
                Some((start, 1))
            };
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_files_and_hunk_formats() {
        let diff = "\
diff --git a/src/main.rs b/src/main.rs
index 1111111..2222222 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,0 +2 @@
+let x = 1; // bad
@@ -10,2 +11,0 @@
-let old1 = 1;
-let old2 = 2;
@@ -20 +21,2 @@
+let a = 1;
+let b = 2;
diff --git a/README.md b/README.md
new file mode 100644
--- /dev/null
+++ b/README.md
@@ -0,0 +1,2 @@
+# Title
+Body
";

        let parsed = parse_unified_diff(diff);
        assert_eq!(parsed.len(), 2);

        let main_diff = parsed.get(&PathBuf::from("src/main.rs")).unwrap();
        assert_eq!(main_diff.added_lines, BTreeSet::from([2, 21, 22]));
        assert_eq!(
            main_diff.synthetic_lines.get(&2).map(String::as_str),
            Some("let x = 1; // bad")
        );

        let readme_diff = parsed.get(&PathBuf::from("README.md")).unwrap();
        assert_eq!(readme_diff.added_lines, BTreeSet::from([1, 2]));
    }

    #[test]
    fn synthesize_source_preserves_line_numbers() {
        let diff = "\
--- a/test.py
+++ b/test.py
@@ -0,0 +3,2 @@
+x = 1
+y = 2 # comment
";
        let parsed = parse_unified_diff(diff);
        let file_diff = parsed.get(&PathBuf::from("test.py")).unwrap();
        let src = file_diff.synthesize_source();
        let lines: Vec<&str> = src.lines().collect();
        assert_eq!(lines, vec!["", "", "x = 1", "y = 2 # comment"]);
    }
}
