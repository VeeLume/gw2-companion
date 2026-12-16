//! What [`crate::t!`] checks while the program compiles: that a message exists in its
//! catalogue's first language and takes exactly the arguments given.
//!
//! `const fn`s over the FTL source, so a missing key or a wrong argument name stops
//! the build with a message naming both. They read only what they need: an entry
//! starts at the beginning of a line (`id =`); its body runs on over indented lines
//! and lines starting with `}`, `[`, `*` or `.`; a variable is `$name` inside a
//! placeable. A message that takes its variables from a referenced message
//! (`a = { b }` where `b` uses `$n`) is not followed: give it the variables itself.
//! [`super::Catalogue::problems`] checks the same with Fluent's own parser.

/// Where the body of message `id` sits in `source`: from after its `=` to the start of
/// the next entry. `None` when there is no such message.
pub const fn body(source: &str, id: &str) -> Option<(usize, usize)> {
    let s = source.as_bytes();
    let id = id.as_bytes();
    let mut i = 0;
    while i < s.len() {
        // At the start of a line.
        if starts_with_at(s, i, id) {
            let mut j = i + id.len();
            while j < s.len() && s[j] == b' ' {
                j += 1;
            }
            if j < s.len() && s[j] == b'=' {
                let start = j + 1;
                return Some((start, entry_end(s, start)));
            }
        }
        i = next_line(s, i);
    }
    None
}

/// Whether `source` has a message `id`.
pub const fn has_message(source: &str, id: &str) -> bool {
    body(source, id).is_some()
}

/// Whether message `id` uses the variable `$name`.
pub const fn uses(source: &str, id: &str, name: &str) -> bool {
    let Some((start, end)) = body(source, id) else {
        return false;
    };
    let s = source.as_bytes();
    let mut at = start;
    while let Some((from, to)) = next_variable(s, start, at, end) {
        if eq(s, from, to, name.as_bytes()) {
            return true;
        }
        at = to;
    }
    false
}

/// How many distinct variables message `id` uses.
pub const fn variable_count(source: &str, id: &str) -> usize {
    let Some((start, end)) = body(source, id) else {
        return 0;
    };
    let s = source.as_bytes();
    let mut count = 0;
    let mut at = start;
    while let Some((from, to)) = next_variable(s, start, at, end) {
        // Counted at its first use only.
        let mut seen = false;
        let mut before = start;
        while let Some((b_from, b_to)) = next_variable(s, start, before, from) {
            if b_to <= from && same(s, b_from, b_to, from, to) {
                seen = true;
                break;
            }
            before = b_to;
        }
        if !seen {
            count += 1;
        }
        at = to;
    }
    count
}

/// The next `$name` inside a placeable at or after `at` and before `end`, as a byte
/// range of the name (without the `$`), in the body starting at `start`. Placeables
/// nest; string literals in them are skipped. The depth is found by scanning from the
/// body's start each time: bodies are short.
const fn next_variable(s: &[u8], start: usize, at: usize, end: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut i = start;
    while i < end {
        let c = s[i];
        if depth > 0 && c == b'"' {
            i += 1;
            while i < end && s[i] != b'"' {
                if s[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
        } else if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth = depth.saturating_sub(1);
        } else if c == b'$' && depth > 0 && i + 1 < end && s[i + 1].is_ascii_alphabetic() {
            let from = i + 1;
            let mut to = from;
            while to < end && (s[to].is_ascii_alphanumeric() || s[to] == b'_' || s[to] == b'-') {
                to += 1;
            }
            if from >= at {
                return Some((from, to));
            }
            i = to;
            continue;
        }
        i += 1;
    }
    None
}

/// Whether the line starting at `i` continues the entry above it.
const fn is_continuation(s: &[u8], i: usize) -> bool {
    if i >= s.len() {
        return false;
    }
    matches!(
        s[i],
        b' ' | b'\t' | b'\r' | b'\n' | b'}' | b'[' | b'*' | b'.'
    )
}

/// Where the entry whose body starts at `start` ends: the start of the next line that
/// is not a continuation (blank lines inside a message belong to it).
const fn entry_end(s: &[u8], start: usize) -> usize {
    let mut i = next_line(s, start);
    while i < s.len() && is_continuation(s, i) {
        i = next_line(s, i);
    }
    i
}

const fn next_line(s: &[u8], at: usize) -> usize {
    let mut i = at;
    while i < s.len() && s[i] != b'\n' {
        i += 1;
    }
    if i < s.len() { i + 1 } else { i }
}

/// Whether `s` holds `id` at `i`, at the start of a line.
const fn starts_with_at(s: &[u8], i: usize, id: &[u8]) -> bool {
    if i > 0 && s[i - 1] != b'\n' {
        return false;
    }
    if i + id.len() > s.len() {
        return false;
    }
    let mut k = 0;
    while k < id.len() {
        if s[i + k] != id[k] {
            return false;
        }
        k += 1;
    }
    true
}

const fn eq(s: &[u8], from: usize, to: usize, name: &[u8]) -> bool {
    if to - from != name.len() {
        return false;
    }
    let mut k = 0;
    while k < name.len() {
        if s[from + k] != name[k] {
            return false;
        }
        k += 1;
    }
    true
}

const fn same(s: &[u8], a_from: usize, a_to: usize, b_from: usize, b_to: usize) -> bool {
    if a_to - a_from != b_to - b_from {
        return false;
    }
    let mut k = 0;
    while k < a_to - a_from {
        if s[a_from + k] != s[b_from + k] {
            return false;
        }
        k += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const FTL: &str = "\
# A comment = not a message
hello = Hello
ago = { $count ->
    [one] 1 minute ago
   *[other] { $count } minutes ago
}
name-and-age = { $name } is { $age } years old, { $name }.
literal = Costs $5 { \"$x\" }

    .attr = { $inner }
-term = { $t }
after = After
";

    #[test]
    fn messages_are_found_at_the_start_of_a_line_only() {
        assert!(has_message(FTL, "hello"));
        assert!(has_message(FTL, "after"));
        assert!(!has_message(FTL, "comment"));
        assert!(!has_message(FTL, "ello"));
        assert!(!has_message(FTL, "term"));
        assert!(!has_message(FTL, "hell"));
    }

    #[test]
    fn variables_are_read_inside_placeables() {
        assert!(uses(FTL, "ago", "count"));
        assert_eq!(variable_count(FTL, "ago"), 1);
        assert_eq!(variable_count(FTL, "name-and-age"), 2);
        assert!(uses(FTL, "name-and-age", "age"));
        assert!(!uses(FTL, "name-and-age", "ag"));
        assert_eq!(variable_count(FTL, "hello"), 0);
        // Text and string literals hold no variables; attributes are the message's.
        assert!(!uses(FTL, "literal", "x"));
        assert!(uses(FTL, "literal", "inner"));
        assert_eq!(variable_count(FTL, "literal"), 1);
        assert_eq!(variable_count(FTL, "after"), 0);
    }

    /// A checkout on Windows may turn the files' line ends into CRLF.
    #[test]
    fn crlf_line_ends_read_the_same() {
        let crlf = FTL.replace('\n', "\r\n");
        assert!(has_message(&crlf, "after"));
        assert_eq!(variable_count(&crlf, "ago"), 1);
        assert_eq!(variable_count(&crlf, "name-and-age"), 2);
        assert!(uses(&crlf, "literal", "inner"));
    }
}
