//! Port of src/MarkdownDetector.lua (Issue #788).

use crate::tools::lua_pattern::{gmatch, lmatch, match1, try_lmatch};

/// Result of `MarkdownDetector.analyze`.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub score: i64,
    pub is_markdown: bool,
    pub reason: String,
}

/// l_splitLines: split on "\n"; a trailing "\n" gives no empty last line.
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
    let mut v: Vec<&str> = text.split('\n').collect();
    if text.is_empty() || text.ends_with('\n') {
        v.pop();
    }
    v
}

pub(crate) fn is_match(s: &str, pat: &str) -> bool {
    lmatch(s, pat, 1).is_some()
}

fn gmatch_count(s: &str, pat: &str) -> usize {
    gmatch(s, pat).len()
}

/// `MarkdownDetector.isMarkdown(text)`
// shortcut: a pattern error (the Lua code builds one pattern from user text)
// is a Lua error in Lmod; here it means "not markdown".
pub fn is_markdown(text: &str) -> bool {
    try_is_markdown(text).unwrap_or(false)
}

/// `MarkdownDetector.isMarkdown(text)`; Err holds the Lua error message.
pub fn try_is_markdown(text: &str) -> Result<bool, String> {
    if text.len() < 30 {
        return Ok(false);
    }
    let orig = split_lines(text);
    let lines: Vec<String> = orig.iter().map(|l| match1(l, "^%s*(.-)%s*$").unwrap_or_default()).collect();
    let (mut atx, mut setext, mut lists, mut emphasis, mut code, mut links, mut images) = (0, 0, 0, 0, 0, 0, 0);
    for (i, line) in lines.iter().enumerate() {
        let line = line.as_str();
        if is_match(line, "^#+%s+%S") {
            atx += 1;
        }
        if i > 0 && (is_match(line, "^===+$") || is_match(line, "^---+$")) && lines[..i].iter().any(|l| !l.is_empty()) {
            setext += 1;
        }
        if is_match(orig[i], "^%s?%s?%s?[-*+]%s+%S") || is_match(orig[i], "^%s?%s?%s?%d+%.%s+%S") {
            lists += 1;
        }
        emphasis += gmatch_count(line, "%*%*[^*%s][^*]*[^*%s]%*%*");
        emphasis += single_marks(line, "%*[^*%s][^*]*[^*%s]%*", '*')?;
        emphasis += gmatch_count(line, "__[^_%s][^_]*[^_%s]__");
        emphasis += single_marks(line, "_[^_%s][^_]*[^_%s]_", '_')?;
        code += gmatch_count(line, "`[^`]+`");
        if is_match(line, "^```") {
            code += 2;
        }
        links += gmatch_count(line, "%[[^%]]+%]%([^%)]+%)");
        images += gmatch_count(line, "!%[([^%]]*)%]%([^%)]+%)");
    }
    let empty = lines.iter().filter(|l| l.is_empty()).count();
    let long = lines.iter().filter(|l| l.len() > 60).count();
    let structure = lines.len() > 5 && empty > 1 && long > 2;

    let mut score = 0;
    if atx > 0 {
        score += 3
    }
    if setext > 0 {
        score += 3
    }
    if code > 1 {
        score += 3
    }
    if links > 0 {
        score += 2
    }
    if images > 0 {
        score += 2
    }
    if lists > 1 {
        score += 2
    }
    if emphasis > 0 {
        score += 1
    }
    if structure && (lists > 0 || emphasis > 0 || code > 0 || links > 0 || images > 0) {
        score += 1;
    }
    Ok(score >= 3)
}

/// Italic matches that are not inside a double mark. Like Lua, only the mark is
/// escaped in the built pattern, so other magic characters in the text stay active.
fn single_marks(line: &str, pat: &str, mark: char) -> Result<usize, String> {
    let mut n = 0;
    for m in gmatch(line, pat) {
        let m = m[0].as_str();
        let mut p = format!("%{mark}");
        for c in m.chars() {
            if c == mark {
                p.push('%');
            }
            p.push(c);
        }
        p.push('%');
        p.push(mark);
        if try_lmatch(line, &p, 1)?.is_none() {
            n += 1;
        }
    }
    Ok(n)
}

/// `MarkdownDetector.analyze(text)`
pub fn analyze(text: &str) -> Analysis {
    if text.len() < 30 {
        return Analysis { score: 0, is_markdown: false, reason: "Too short or empty".into() };
    }
    let is_markdown = is_markdown(text);
    Analysis {
        score: if is_markdown { 3 } else { 0 },
        is_markdown,
        reason: if is_markdown { "Multiple markdown indicators found" } else { "Insufficient markdown indicators" }.into(),
    }
}
