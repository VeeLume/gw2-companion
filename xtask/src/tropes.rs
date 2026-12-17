//! `cargo xtask tropes`: refuse the text habits that make a UI read as machine-written.
//!
//! Checks the string literals (not comments) of the crates whose text reaches the
//! screen: the app, the kit, the shell and gw2-core (its errors are shown as they are),
//! and the messages (not comments) of their Fluent catalogues (`.ftl`). Each trope
//! names what to do instead. A literal that really needs one says so on its line or
//! the line above: `// tropes: allow (why)`.
//!
//! It also refuses UI text written into the kit's code rather than its catalogue: a
//! string literal in `crates/kit/src` (tests aside) that starts like a word in a
//! sentence (a capital, then a small letter: "Save", "Try again"). Text the kit shows
//! comes from `crates/kit/locales` through `kt!`. A literal that is not shown (a font's
//! name, a key context) says so: `// l10n: literal (why)` on its line or the line
//! above. Developer text (logs, panics) starts in lower case and is not read; a shown
//! fragment in lower case ("smallest first") is not caught either.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::workspace_root;

/// The crates checked, relative to the workspace root.
const SCANNED: &[&str] = &[
    "app/src",
    "crates/kit",
    "crates/shell/src",
    "crates/gw2-core/src",
];

const ALLOW: &str = "tropes: allow";

/// Where UI text must come from the catalogue.
const KIT_SOURCE: &str = "crates/kit/src";
const LITERAL_ALLOW: &str = "l10n: literal";

struct Trope {
    pattern: &'static str,
    name: &'static str,
    instead: &'static str,
}

const TROPES: &[Trope] = &[
    Trope {
        pattern: "\u{b7}",
        name: "a middle dot joining facts",
        instead: "give each fact its place: parts::facts, a section_header count, \
                  DataRow::detail, a badge, or a sentence",
    },
    Trope {
        pattern: "\u{2022}",
        name: "a bullet joining facts",
        instead: "use a list, parts::facts or a sentence",
    },
    Trope {
        pattern: "\u{2014}",
        name: "an em dash",
        instead: "write two sentences, or use a colon or parentheses",
    },
    Trope {
        pattern: "\u{2026}",
        name: "an ellipsis",
        instead: "show the wait (Button::loading, parts::spinner, loading, skeleton_rows) \
                  instead of saying it; a field hint needs none",
    },
    Trope {
        pattern: "...",
        name: "three dots",
        instead: "show the wait (Button::loading, parts::spinner, loading, skeleton_rows) \
                  instead of saying it; a field hint needs none",
    },
    Trope {
        pattern: " | ",
        name: "a pipe joining facts",
        instead: "give each fact its place: parts::facts, a section_header count or a sentence",
    },
];

pub fn check() -> Result<()> {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in SCANNED {
        collect_files(&root.join(dir), "rs", &mut files)?;
        collect_files(&root.join(dir), "ftl", &mut files)?;
    }
    // A crate's catalogue sits beside its sources.
    for dir in ["app/locales", "crates/shell/locales"] {
        if root.join(dir).is_dir() {
            collect_files(&root.join(dir), "ftl", &mut files)?;
        }
    }
    files.sort();
    files.dedup();
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file)?;
        let shown = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .display()
            .to_string()
            .replace('\\', "/");
        let problems = if file.extension().is_some_and(|e| e == "ftl") {
            check_catalogue(&text)
        } else {
            let mut problems = check_source(&text);
            let is_test = file.file_name().is_some_and(|n| n == "tests.rs");
            if shown.starts_with(KIT_SOURCE) && !is_test {
                problems.extend(check_kit_literals(&text));
            }
            problems
        };
        for problem in problems {
            found.push(format!("{shown}:{problem}"));
        }
    }
    if found.is_empty() {
        println!("no tropes ({} files)", files.len());
        Ok(())
    } else {
        for line in &found {
            eprintln!("{line}");
        }
        bail!("{} trope(s) in UI text", found.len())
    }
}

fn collect_files(dir: &Path, extension: &str, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_files(&path, extension, files)?;
        } else if path.extension().is_some_and(|e| e == extension) {
            files.push(path);
        }
    }
    Ok(())
}

/// `line: problem` for each trope in a message of a Fluent catalogue (comments are
/// skipped). A message line that needs one says so in a comment line above it.
fn check_catalogue(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut problems = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if i > 0 && lines[i - 1].contains(ALLOW) {
            continue;
        }
        for trope in TROPES.iter().filter(|t| line.contains(t.pattern)) {
            problems.push(format!("{}: {}; {}", i + 1, trope.name, trope.instead));
        }
    }
    problems
}

/// Where a file's inline test module starts (`#[cfg(test)]` then `mod … {`), if it has
/// one: the kit keeps it last.
fn test_module_start(source: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = source[from..].find("#[cfg(test)]") {
        let start = from + at;
        let rest = source[start + "#[cfg(test)]".len()..].trim_start();
        if rest.starts_with("mod ") && rest.lines().next().is_some_and(|l| l.ends_with('{')) {
            return Some(start);
        }
        from = start + 1;
    }
    None
}

/// `line: problem` for each string literal of kit code that reads as UI text: it
/// belongs in the kit's catalogue. Test modules at the end of a file are skipped.
fn check_kit_literals(source: &str) -> Vec<String> {
    let code = &source[..test_module_start(source).unwrap_or(source.len())];
    let lines: Vec<&str> = code.lines().collect();
    let allowed = |line: usize| {
        let at = |i: usize| lines.get(i).is_some_and(|l| l.contains(LITERAL_ALLOW));
        at(line - 1) || (line >= 2 && at(line - 2))
    };
    let mut problems = Vec::new();
    for (line, literal) in string_literals(code) {
        let mut chars = literal.chars();
        let reads_as_text = matches!(
            (chars.next(), chars.next()),
            (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase()
        );
        // A type's name in its Debug output and a key context are never shown.
        let named = lines.get(line - 1).is_some_and(|l| {
            l.contains("debug_struct(") || l.contains("debug_tuple(") || l.contains("key_context(")
        });
        if reads_as_text && !named && !allowed(line) {
            problems.push(format!(
                "{line}: UI text \"{literal}\" in code; put it in crates/kit/locales and \
                 show it with kt!, or mark a literal that is not shown `// l10n: literal (why)`"
            ));
        }
    }
    problems
}

/// `line: problem` for each trope in a string literal of `source`.
fn check_source(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    let allowed = |line: usize| {
        let at = |i: usize| lines.get(i).is_some_and(|l| l.contains(ALLOW));
        at(line - 1) || (line >= 2 && at(line - 2))
    };
    let mut problems = Vec::new();
    for (line, literal) in string_literals(source) {
        if allowed(line) {
            continue;
        }
        for trope in TROPES.iter().filter(|t| literal.contains(t.pattern)) {
            problems.push(format!("{line}: {}; {}", trope.name, trope.instead));
        }
    }
    problems
}

/// The string literals of Rust source with the (1-based) line each starts on. Skips
/// comments, char literals and lifetimes; handles escapes and raw strings.
fn string_literals(source: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let count_lines =
        |from: usize, to: usize| chars[from..to].iter().filter(|&&c| c == '\n').count();
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if next == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                let start = i;
                let mut depth = 0;
                while i < chars.len() {
                    if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
                line += count_lines(start, i);
            }
            '\'' => {
                // A char literal ('x', '\n', '\u{b7}') or a lifetime ('a).
                if next == Some('\\') {
                    // Past the quote, the backslash and the escaped character.
                    i += 3;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if chars.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            'r' if raw_string_start(&chars, i).is_some() => {
                let (hashes, body) = raw_string_start(&chars, i).unwrap_or_default();
                let start_line = line;
                let mut j = body;
                let closes = |j: usize| {
                    chars[j] == '"' && (1..=hashes).all(|k| chars.get(j + k) == Some(&'#'))
                };
                while j < chars.len() && !closes(j) {
                    j += 1;
                }
                out.push((start_line, chars[body..j.min(chars.len())].iter().collect()));
                line += count_lines(i, j.min(chars.len()));
                i = j + 1 + hashes;
            }
            '"' => {
                let start = i;
                let mut literal = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        literal.push(chars[i]);
                        i += 1;
                    }
                    if let Some(&c) = chars.get(i) {
                        literal.push(c);
                    }
                    i += 1;
                }
                out.push((line, literal));
                line += count_lines(start, i.min(chars.len()));
                i += 1;
            }
            _ => {
                // Skip identifiers whole, so the `r` in `for` or `br` is never a raw string.
                if c.is_alphanumeric() || c == '_' {
                    let start = i;
                    while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                        i += 1;
                    }
                    let word: String = chars[start..i].iter().collect();
                    // `r"…"`, `br"…"`, `r#"…"#`: let the next round read the raw string.
                    if (word == "r" || word == "br") && matches!(chars.get(i), Some('"' | '#')) {
                        i -= 1;
                        if raw_string_start(&chars, i).is_some() {
                            continue;
                        }
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
    out
}

/// At an `r` that opens a raw string (`r"`, `r#"`, …): its `#` count and the index of
/// its first character.
fn raw_string_start(chars: &[char], at: usize) -> Option<(usize, usize)> {
    if chars.get(at) != Some(&'r') {
        return None;
    }
    let before = at.checked_sub(1).and_then(|b| chars.get(b));
    if before.is_some_and(|&c| (c.is_alphanumeric() || c == '_') && c != 'b') {
        return None;
    }
    let mut j = at + 1;
    while chars.get(j) == Some(&'#') {
        j += 1;
    }
    (chars.get(j) == Some(&'"')).then_some((j - at - 1, j + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_are_found_and_comments_skipped() {
        let source = "// a \u{b7} comment\nlet a = \"x \u{b7} y\"; /* \"no\" */\nlet c = '\"';\nlet q = '\\'';\nfn f<'a>() {}\nlet r = r#\"raw \u{2014} \"quoted\"\"#;\nlet s = \"esc \\\" q\";\n";
        let literals: Vec<_> = string_literals(source)
            .into_iter()
            .map(|(_, s)| s)
            .collect();
        assert_eq!(
            literals,
            ["x \u{b7} y", "raw \u{2014} \"quoted\"", "esc \\\" q"]
        );
    }

    #[test]
    fn tropes_are_reported_with_their_line_unless_allowed() {
        let source = "let a = 1;\nlet b = \"Wallet \u{b7} 3\";\n// tropes: allow (a test)\nlet c = \"a | b\";\nlet d = \"Loading\u{2026}\";\n";
        let problems = check_source(source);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].starts_with("2: a middle dot"), "{problems:?}");
        assert!(problems[1].starts_with("5: an ellipsis"), "{problems:?}");
    }

    #[test]
    fn identifiers_ending_in_r_are_not_raw_strings() {
        let source = "for x in y { f(\"a\") }\nlet br = b\"\u{b7}\";\n";
        let literals: Vec<_> = string_literals(source)
            .into_iter()
            .map(|(_, s)| s)
            .collect();
        assert_eq!(literals, ["a", "\u{b7}"]);
    }

    #[test]
    fn catalogue_messages_are_checked_and_comments_skipped() {
        let source = "# a \u{2014} comment\nok = Fine\nbad = Loading\u{2026}\n# tropes: allow (a test)\nfine = a | b\n";
        let problems = check_catalogue(source);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("3: an ellipsis"), "{problems:?}");
    }

    #[test]
    fn kit_text_in_code_is_refused_unless_marked() {
        let source = "let a = \"Save\";\nlet b = \"snapshot saved\";\n// l10n: literal (a font)\nlet c = \"Segoe UI\";\nlet d = \"OK\";\n#[cfg(test)]\nmod tests {\n    let e = \"Try again\";\n}\n";
        let problems = check_kit_literals(source);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].starts_with("1: UI text \"Save\""),
            "{problems:?}"
        );
    }

    /// So `cargo test` (and CI) checks the workspace's UI text too.
    #[test]
    fn the_ui_text_has_no_tropes() {
        check().unwrap();
    }
}
