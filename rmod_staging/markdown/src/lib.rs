//! Port of Lmod src/MarkdownDetector.lua and src/MarkdownProcessor.lua (Issue #788).
//! Works on bytes like Lua; all edits happen at ASCII boundaries, so UTF-8 stays valid.

mod lpat;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const ITALIC: &str = "\x1b[3m";
const UNDERLINE: &str = "\x1b[4m";
const BLUE: &str = "\x1b[34m";
const CYAN: &str = "\x1b[36m";

/// Lua l_splitLines: split on "\n"; a trailing "\n" gives no empty last line.
fn split_lines(text: &[u8]) -> Vec<&[u8]> {
    let mut v: Vec<&[u8]> = text.split(|&c| c == b'\n').collect();
    if text.is_empty() || text.ends_with(b"\n") {
        v.pop();
    }
    v
}

fn is_match(s: &[u8], pat: &str) -> bool {
    lpat::str_match(s, pat.as_bytes()).expect("static pattern").is_some()
}

fn gmatch_count(s: &[u8], pat: &str) -> usize {
    lpat::gmatch(s, pat.as_bytes()).expect("static pattern").len()
}

fn gsub(s: &[u8], pat: &str, f: impl FnMut(&[&[u8]]) -> Vec<u8>) -> Vec<u8> {
    lpat::gsub(s, pat.as_bytes(), f).expect("static pattern")
}

/// MarkdownProcessor l_supportsColor. Its regression-test check is dead code
/// (require("utils") returns true, not a function), so it is left out.
/// lmod_colorize: env LMOD_COLORIZE; term: env TERM (both read once at module load).
pub fn supports_color(lmod_colorize: Option<&str>, term: Option<&str>) -> bool {
    let colorize = lmod_colorize.unwrap_or("").to_ascii_uppercase();
    if colorize == "NO" {
        return false;
    }
    let term = term.unwrap_or("");
    colorize == "YES" || term.contains("color") || term.contains("xterm") || term.contains("screen")
}

/// MarkdownDetector.isMarkdown. Err holds the Lua error message: the Lua code
/// builds a pattern from user text, and some text makes an invalid pattern.
/// text: the help() or whatis() string of a modulefile.
pub fn is_markdown(text: &str) -> Result<bool, String> {
    let text = text.as_bytes();
    if text.len() < 30 {
        return Ok(false);
    }
    let orig = split_lines(text);
    let lines: Vec<&[u8]> = orig
        .iter()
        .map(|l| lpat::str_match(l, b"^%s*(.-)%s*$").expect("static pattern").map_or(&b""[..], |c| c[0]))
        .collect();
    let (mut atx, mut setext, mut lists, mut emphasis, mut code, mut links, mut images) = (0, 0, 0, 0, 0, 0, 0);
    for (i, &line) in lines.iter().enumerate() {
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
        emphasis += single_marks(line, "%*[^*%s][^*]*[^*%s]%*", b'*')?;
        emphasis += gmatch_count(line, "__[^_%s][^_]*[^_%s]__");
        emphasis += single_marks(line, "_[^_%s][^_]*[^_%s]_", b'_')?;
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
    if atx > 0 { score += 3 }
    if setext > 0 { score += 3 }
    if code > 1 { score += 3 }
    if links > 0 { score += 2 }
    if images > 0 { score += 2 }
    if lists > 1 { score += 2 }
    if emphasis > 0 { score += 1 }
    if structure && (lists > 0 || emphasis > 0 || code > 0 || links > 0 || images > 0) {
        score += 1;
    }
    Ok(score >= 3)
}

/// Italic matches that are not inside a double mark. Like Lua, only the mark is
/// escaped in the built pattern, so other magic characters in the text stay active.
fn single_marks(line: &[u8], pat: &str, mark: u8) -> Result<usize, String> {
    let mut n = 0;
    for m in lpat::gmatch(line, pat.as_bytes()).expect("static pattern") {
        let mut p = vec![b'%', mark];
        for &c in m {
            if c == mark {
                p.push(b'%');
            }
            p.push(c);
        }
        p.extend([b'%', mark]);
        if lpat::str_match(line, &p)?.is_none() {
            n += 1;
        }
    }
    Ok(n)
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
        match lpat::str_match(line, b"^(#+)%s+(.+)$").expect("static pattern") {
            Some(c) => match c[0].len() {
                1 => self.fmt(&c[1].to_ascii_uppercase(), &format!("{BOLD}{CYAN}")),
                2 => self.fmt(c[1], BOLD),
                _ => self.fmt(c[1], UNDERLINE),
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
        if let Some(c) = lpat::str_match(line, b"^(%s*)([-*+])%s+(.+)$").expect("static pattern") {
            return [c[0], &self.fmt("•".as_bytes(), CYAN), b" ", &self.inline(c[2])].concat();
        }
        if let Some(c) = lpat::str_match(line, b"^(%s*)(%d+%.)%s+(.+)$").expect("static pattern") {
            return [c[0], &self.fmt(c[1], CYAN), b" ", &self.inline(c[2])].concat();
        }
        line.to_vec()
    }
}

/// MarkdownProcessor.toTerminal.
/// text: the help() or whatis() string; use_color: USE_COLOR, see supports_color().
pub fn to_terminal(text: &str, use_color: bool) -> String {
    let pr = Proc { color: use_color };
    let lines = split_lines(text.as_bytes());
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
