use std::path::{Path, PathBuf};

fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            assert!(
                !name(&path).contains('_'),
                "directory name {:?} must not contain underscores",
                path
            );
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            assert!(
                !name(&path).contains('_'),
                "module file name {:?} must not contain underscores",
                path
            );
            found.push(path);
        }
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn comment_lines(source: &str) -> Vec<usize> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut index = 0;
    let mut line = 1;
    while index < chars.len() {
        let current = chars[index];
        match current {
            '\n' => line += 1,
            '/' if chars.get(index + 1) == Some(&'/') => {
                found.push(line);
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
                continue;
            }
            '/' if chars.get(index + 1) == Some(&'*') => {
                found.push(line);
                let mut depth = 1;
                index += 2;
                while index < chars.len() && depth > 0 {
                    if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
                        depth -= 1;
                        index += 2;
                        continue;
                    }
                    if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
                        depth += 1;
                        index += 2;
                        continue;
                    }
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
                continue;
            }
            '"' => {
                index += 1;
                while index < chars.len() {
                    if chars[index] == '\\' {
                        index += 2;
                        continue;
                    }
                    if chars[index] == '"' {
                        break;
                    }
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    index += 1;
                }
            }
            '\'' => {
                index += 1;
                if chars.get(index) == Some(&'\\') {
                    index += 1;
                    while index < chars.len() && chars[index] != '\'' {
                        index += 1;
                    }
                } else if chars.get(index + 1) == Some(&'\'') {
                    index += 1;
                } else {
                    continue;
                }
            }
            'r' if !chars[index.saturating_sub(1)].is_alphanumeric()
                && chars[index.saturating_sub(1)] != '_' =>
            {
                let mut hashes = 1;
                while chars.get(index + hashes) == Some(&'#') {
                    hashes += 1;
                }
                if chars.get(index + hashes) == Some(&'"') {
                    let closing: String = std::iter::once('"')
                        .chain(std::iter::repeat_n('#', hashes - 1))
                        .collect();
                    index += hashes + 1;
                    let mut rung = String::new();
                    while index < chars.len() {
                        rung.push(chars[index]);
                        if rung.ends_with(&closing) {
                            rung.clear();
                            break;
                        }
                        if chars[index] == '\n' {
                            line += 1;
                        }
                        if rung.len() > closing.len() + 2 {
                            rung.remove(0);
                        }
                        index += 1;
                    }
                }
            }
            _ => {}
        }
        index += 1;
    }
    found
}

#[test]
fn first_party_sources_contain_no_comments() {
    let mut files = Vec::new();
    sources(Path::new("src"), &mut files);
    sources(Path::new("tests"), &mut files);
    assert!(
        files.len() >= 12,
        "expected the scanner to find the crate sources, found {}",
        files.len()
    );
    for path in &files {
        let text = std::fs::read_to_string(path).expect("readable source");
        let lines = comment_lines(&text);
        assert!(
            lines.is_empty(),
            "{} contains comments on lines {lines:?}",
            path.display()
        );
    }
}

#[test]
fn the_scanner_detects_every_comment_form() {
    let sample = "let a = 1; // trailing\n/* block */\n/// doc\n//! inner\nlet s = \"not // a comment\";\nlet u = \"https://example.invalid/x\";\nlet r = r#\"raw /* keep */ \"#;\nlet c = '/';\nlet d = '\\n';\nlet e = b'x';\nlet f: &'a str = \"x\";\n";
    assert_eq!(comment_lines(sample), vec![1, 2, 3, 4]);
    assert_eq!(
        comment_lines(
            "let url = \"https://x.test\"; let c = '/'; let d = '\\''; let raw = r\"// no\";"
        ),
        Vec::new()
    );
}
