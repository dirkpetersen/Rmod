//! Port of src/MarkdownProcessor.lua (Issue #788).

use crate::markdown_detector::split_lines;
use crate::tools::lua_pattern::{gsub_bytes_fn, lmatch};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const ITALIC: &str = "\x1b[3m";
const UNDERLINE: &str = "\x1b[4m";
const BLUE: &str = "\x1b[34m";
const CYAN: &str = "\x1b[36m";

/// l_supportsColor. Its regression-test check is dead code (require("utils")
/// returns true, not a function), so it is left out.
pub fn supports_color(lmod_colorize: Option<&str>, term: Option<&str>) -> bool {
    let colorize = lmod_colorize.unwrap_or("").to_ascii_uppercase();
    if colorize == "NO" {
        return false;
    }
    let term = term.unwrap_or("");
    colorize == "YES" || term.contains("color") || term.contains("xterm") || term.contains("screen")
}

fn is_match(s: &[u8], pat: &str) -> bool {
    lmatch(&String::from_utf8_lossy(s), pat, 1).is_some()
}

/// `s:match(pat)` captures as bytes (all patterns used here split at ASCII chars).
fn str_match(s: &[u8], pat: &str) -> Option<Vec<Vec<u8>>> {
    let mut r = None;
    gsub_bytes_fn(s, pat, Some(1), |_, caps| {
        r = Some(caps.to_vec());
        None
    });
    r
}

/// gsub with a function on bytes (a capture can hold part of a UTF-8 char).
fn gsub(s: &[u8], pat: &str, mut f: impl FnMut(&[&[u8]]) -> Vec<u8>) -> Vec<u8> {
    gsub_bytes_fn(s, pat, None, |_, caps| {
        let c: Vec<&[u8]> = caps.iter().map(Vec::as_slice).collect();
        Some(f(&c))
    })
    .0
}

struct Proc {
    color: bool,
}

impl Proc {
    fn fmt(&self, text: &[u8], code: &str) -> Vec<u8> {
        if self.color {
            [code.as_bytes(), text, RESET.as_bytes()].concat()
        } else {
            text.to_vec()
        }
    }

    fn header(&self, line: &[u8]) -> Vec<u8> {
        match str_match(line, "^(#+)%s+(.+)$") {
            Some(c) => match c[0].len() {
                1 => self.fmt(&c[1].to_ascii_uppercase(), &format!("{BOLD}{CYAN}")),
                2 => self.fmt(&c[1], BOLD),
                _ => self.fmt(&c[1], UNDERLINE),
            },
            None => line.to_vec(),
        }
    }

    fn emphasis(&self, t: &[u8]) -> Vec<u8> {
        let t = gsub(t, "(%*%*)([^*]+)(%*%*)", |c| self.fmt(c[1], BOLD));
        let t = gsub(&t, "(__)([^_]+)(__)", |c| self.fmt(c[1], BOLD));
        let t = gsub(&t, "([^*])(%*)([^*%s][^*]*)(%*)([^*])", |c| [c[0], &self.fmt(c[2], ITALIC), c[4]].concat());
        let t = gsub(&t, "^(%*)([^*%s][^*]*)(%*)", |c| self.fmt(c[1], ITALIC));
        let t = gsub(&t, "([^_])(_)([^_%s][^_]*)(_)([^_])", |c| [c[0], &self.fmt(c[2], ITALIC), c[4]].concat());
        gsub(&t, "^(_)([^_%s][^_]*)(_)", |c| self.fmt(c[1], ITALIC))
    }

    /// l_processInlineFormatting: code spans are hidden as \1N\1 during emphasis.
    fn inline(&self, text: &[u8]) -> Vec<u8> {
        let mut saved: Vec<Vec<u8>> = Vec::new();
        let shielded = gsub(text, "`([^`]+)`", |c| {
            saved.push([b"`", c[0], b"`"].concat());
            format!("\x01{}\x01", saved.len()).into_bytes()
        });
        let t = self.emphasis(&shielded);
        let t = gsub(&t, "\x01(%d+)\x01", |c| {
            let idx = std::str::from_utf8(c[0]).unwrap().parse::<usize>().unwrap_or(0);
            idx.checked_sub(1).and_then(|i| saved.get(i)).cloned().unwrap_or_default()
        });
        let t = gsub(&t, "`([^`]+)`", |c| self.fmt(c[0], &format!("{DIM}{CYAN}")));
        let t = gsub(&t, "!%[([^%]]*)%]%([^%)]*%)", |c| {
            // The Lua pattern has one capture, so url is always nil and shows as "...".
            let alt: &[u8] = if c[0].is_empty() { b"Image" } else { c[0] };
            [&self.fmt(&[b"[Image: ", alt, b"]"].concat(), CYAN), &b" (...)"[..]].concat()
        });
        gsub(&t, "%[([^%]]+)%]%([^%)]*%)", |c| {
            let fmt = format!("{BLUE}{UNDERLINE}");
            [&self.fmt(c[0], &fmt), &b" (...)"[..]].concat()
        })
    }

    fn list_item(&self, line: &[u8]) -> Vec<u8> {
        if let Some(c) = str_match(line, "^(%s*)([-*+])%s+(.+)$") {
            return [&c[0][..], &self.fmt("•".as_bytes(), CYAN), b" ", &self.inline(&c[2])].concat();
        }
        if let Some(c) = str_match(line, "^(%s*)(%d+%.)%s+(.+)$") {
            return [&c[0][..], &self.fmt(&c[1], CYAN), b" ", &self.inline(&c[2])].concat();
        }
        line.to_vec()
    }
}

/// `MarkdownProcessor.toTerminal(markdownText)` with USE_COLOR from LMOD_COLORIZE and TERM.
pub fn to_terminal(markdown_text: &str) -> String {
    let env = |k| crate::tools::bytes::var(k).ok();
    to_terminal_color(markdown_text, supports_color(env("LMOD_COLORIZE").as_deref(), env("TERM").as_deref()))
}

/// `MarkdownProcessor.toTerminal` with an explicit USE_COLOR.
pub fn to_terminal_color(text: &str, use_color: bool) -> String {
    let pr = Proc { color: use_color };
    let lines: Vec<&[u8]> = split_lines(text).into_iter().map(str::as_bytes).collect();
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut in_code = false;
    let mut i = 0;
    let underline = |l: &[u8]| is_match(l, "^===+$") || is_match(l, "^---+$");
    while i < lines.len() {
        let line = lines[i];
        if is_match(line, "^```") {
            in_code = !in_code;
            out.push(if in_code { pr.fmt(b"Code:", DIM) } else { Vec::new() });
        } else if in_code {
            out.push(if line.is_empty() { Vec::new() } else { [&b"  "[..], &pr.fmt(line, &format!("{DIM}{CYAN}"))].concat() });
        } else if i + 1 < lines.len() && underline(lines[i + 1]) {
            out.push(if is_match(lines[i + 1], "^===+$") {
                pr.fmt(&line.to_ascii_uppercase(), &format!("{BOLD}{CYAN}"))
            } else {
                pr.fmt(line, BOLD)
            });
            i += 1;
        } else if underline(line) {
            // setext underline without a header line before it: dropped
        } else if is_match(line, "^#+%s") {
            out.push(pr.header(line));
        } else if is_match(line, "^%s*[-*+]%s") || is_match(line, "^%s*%d+%.%s") {
            out.push(pr.list_item(line));
        } else {
            out.push(pr.inline(line));
        }
        i += 1;
    }
    String::from_utf8(out.join(&b'\n')).expect("edits only at ASCII boundaries")
}

/// `MarkdownProcessor.toPlainText(markdownText)`
pub fn to_plain_text(markdown_text: &str) -> String {
    let mut t = markdown_text.to_string();
    for (pat, repl) in [
        ("\n#+%s+", "\n"),
        ("^#+%s+", ""),
        ("\n===+\n", "\n"),
        ("\n---+\n", "\n"),
        ("%*%*([^*]+)%*%*", "%1"),
        ("__([^_]+)__", "%1"),
        ("%*([^*]+)%*", "%1"),
        ("_([^_]+)_", "%1"),
        ("`([^`]+)`", "%1"),
        ("```[^`]*```", ""),
        ("%[([^%]]+)%]%([^%)]+%)", "%1"),
    ] {
        t = crate::tools::lua_pattern::gsub(&t, pat, repl);
    }
    t = String::from_utf8(gsub(t.as_bytes(), "!%[([^%]]*)%]%([^%)]+%)", |c| if c[0].is_empty() { b"Image".to_vec() } else { c[0].to_vec() })).expect("ASCII edits");
    for (pat, repl) in [("\n%s*[-*+]%s+", "\n• "), ("^%s*[-*+]%s+", "• "), ("\n%s*%d+%.%s+", "\n"), ("^%s*%d+%.%s+", "")] {
        t = crate::tools::lua_pattern::gsub(&t, pat, repl);
    }
    t
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain_text() {
        assert_eq!(super::to_plain_text("# Title\n**bold** and `code`\n- item"), "Title\nbold and code\n• item");
    }
}
