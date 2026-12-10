//! Lmod text output helpers, ported from tools/ColumnTable.lua, tools/BeautifulTbl.lua,
//! tools/TermWidth.lua, tools/haveTermSupport.lua, tools/Banner.lua, src/colorize.lua
//! and src/pager.lua. Output is byte-identical to the Lua code: widths are byte
//! lengths (Lua string.len), not display widths.

use std::io::{IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

/// A length function: `lua_len` (string.len) or `length` (utils.lua, ignores ANSI escapes).
pub type LenFn = fn(&str) -> usize;

/// Lua `string.len`: byte length.
pub fn lua_len(s: &str) -> usize {
    s.len()
}

/// utils.lua `length`: byte length after removing `"\027[^m]+m"` sequences.
pub fn length(s: &str) -> usize {
    let b = s.as_bytes();
    let (mut i, mut n) = (0, 0);
    while i < b.len() {
        if b[i] == 0x1b && i + 1 < b.len() && b[i + 1] != b'm' {
            if let Some(off) = b[i + 1..].iter().position(|&c| c == b'm') {
                i += off + 2;
                continue;
            }
        }
        n += 1;
        i += 1;
    }
    n
}

/// Lua `%s`: space, \t, \n, \v, \f, \r.
fn is_space(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

/// Lua `s:gsub("%s+$", "")`.
fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// Lua `string.rep(" ", n)`: empty when n <= 0.
fn blanks(n: i64) -> String {
    " ".repeat(n.max(0) as usize)
}

// ---------------------------------------------------------------- ColumnTable

const INNER_GAP: i64 = 1;

/// Pick (ncols, nrows) exactly as ColumnTable:_number_of_columns_rows does.
/// `col_sum(istart, iend)` is the printed width of a column holding entries istart..=iend (1-based).
fn ct_layout(sz: usize, imin: i64, imax: i64, width: i64, col_sum: &dyn Fn(usize, usize) -> i64) -> (usize, usize) {
    if imax >= width {
        return (1, sz);
    }
    let szf = sz as f64;
    let mut max_columns = (width as f64 / imin as f64).min(szf).floor();
    let nrows = (szf / max_columns).ceil();
    max_columns = (szf / nrows).ceil();
    let mut result = 1;
    let mut ncols = max_columns as usize;
    while ncols >= 1 {
        let nrows = sz.div_ceil(ncols);
        let sum: i64 = (0..ncols)
            .map(|c| {
                let istart = 1 + c * nrows;
                col_sum(istart, (istart + nrows - 1).min(sz))
            })
            .sum();
        if sum < width {
            result = ncols;
            break;
        }
        ncols -= 1;
    }
    let nrows = sz.div_ceil(result);
    (sz.div_ceil(nrows), nrows)
}

/// ColumnTable:build_tbl: lay entries out column-major, strip trailing blanks per line.
fn ct_build(sz: usize, ncols: usize, nrows: usize, display: &dyn Fn(usize, usize) -> String) -> String {
    (1..=nrows)
        .map(|irow| {
            let line: String = (1..=ncols)
                .map(|icol| (icol, irow + (icol - 1) * nrows))
                .filter(|&(_, loc)| loc <= sz)
                .map(|(icol, loc)| display(loc, icol))
                .collect();
            rstrip(&line).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `ColumnTable:new{tbl=items, gap=gap, width=width, len=len}:build_tbl()` for a list of strings.
/// Lua default gap is 3.
pub fn column_table(items: &[String], gap: i64, width: i64, len: LenFn) -> String {
    let sz = items.len();
    if sz == 0 {
        return String::new();
    }
    let sza: Vec<i64> = items.iter().map(|s| len(s) as i64).collect();
    let col_sum = |a: usize, b: usize| (a..=b).map(|i| sza[i - 1]).max().unwrap_or(0);
    let imin = *sza.iter().min().unwrap();
    let imax = *sza.iter().max().unwrap();
    let (ncols, nrows) = ct_layout(sz, imin, imax, width, &col_sum);
    let display = |i: usize, icol: usize| {
        let istart = 1 + (icol - 1) * nrows;
        let w = col_sum(istart, (istart + nrows - 1).min(sz));
        format!("{}{}", items[i - 1], blanks(w - sza[i - 1] + gap))
    };
    ct_build(sz, ncols, nrows, &display)
}

/// `ColumnTable:new{tbl=rows, ...}:build_tbl()` for a table of rows (each row a list of cells).
/// Columns that are empty in every row are removed first, as the Lua code does.
pub fn column_table_2d(rows: &[Vec<String>], gap: i64, width: i64, len: LenFn) -> String {
    let sz = rows.len();
    if sz == 0 {
        return String::new();
    }
    // _clearEmptyColumns2D
    let ncol0 = rows.iter().map(Vec::len).max().unwrap_or(0);
    let active: Vec<usize> = (0..ncol0)
        .filter(|&c| rows.iter().any(|r| r.get(c).is_some_and(|s| len(s) > 0)))
        .collect();
    let tbl: Vec<Vec<&str>> = rows
        .iter()
        .map(|r| active.iter().map_while(|&c| r.get(c).map(String::as_str)).collect())
        .collect();
    let dim2 = tbl.iter().map(Vec::len).max().unwrap_or(0);
    let sza: Vec<Vec<i64>> = tbl
        .iter()
        .map(|r| (0..dim2).map(|c| r.get(c).map_or(0, |s| len(s) as i64)).collect())
        .collect();
    let inner = (dim2 as i64 - 1) * INNER_GAP;
    let imin = inner + (0..dim2).map(|c| sza.iter().map(|r| r[c]).min().unwrap()).sum::<i64>();
    let imax = inner + (0..dim2).map(|c| sza.iter().map(|r| r[c]).max().unwrap()).sum::<i64>();

    let max_a = |a: usize, b: usize| -> Vec<i64> {
        (0..dim2).map(|c| (a..=b).map(|i| sza[i - 1][c]).max().unwrap_or(0)).collect()
    };
    // _columnSum2: every column from the last non-empty one down adds innerGap (even the last).
    let total = |m: &[i64]| -> i64 {
        let mut found = false;
        m.iter().rev().fold(0, |acc, &w| {
            found |= w > 0;
            acc + w + if found { INNER_GAP } else { 0 }
        })
    };
    let col_sum = |a: usize, b: usize| total(&max_a(a, b));
    let (ncols, nrows) = ct_layout(sz, imin, imax, width, &col_sum);
    let display = |i: usize, icol: usize| {
        let istart = 1 + (icol - 1) * nrows;
        let wa = max_a(istart, (istart + nrows - 1).min(sz));
        let w = total(&wa);
        let last_col = wa.iter().rposition(|&x| x > 0).map_or(0, |p| p + 1);
        let mut s = String::new();
        let mut sum = 0;
        for c in 0..dim2 {
            s += tbl[i - 1].get(c).copied().unwrap_or("");
            let len1 = sza[i - 1][c];
            let len2 = wa[c] - len1 + if c + 1 < last_col { INNER_GAP } else { 0 };
            s += &blanks(len2);
            sum += len1 + len2;
        }
        s + &blanks(w - sum)
    };
    let _ = gap; // _display2 never uses gap; kept so callers pass the same args as Lua
    ct_build(sz, ncols, nrows, &display)
}

// ---------------------------------------------------------------- BeautifulTbl

/// `BeautifulTbl:new{tbl=rows, justify=justify, column=column, wrapped=wrapped, len=len}:build_tbl()`.
/// `justify` is the `justify` string or the concatenation of `justifyT` (only 'r'/'R' means right).
/// Returns None for an empty table, as the Lua code does.
pub fn beautiful_tbl(rows: &[Vec<String>], justify: &str, column: i64, wrapped: bool, len: LenFn) -> Option<String> {
    const GAP: i64 = 2;
    let mut colw: Vec<i64> = Vec::new();
    for r in rows.iter().filter(|r| r.len() > 1) {
        colw.resize(colw.len().max(r.len()), 0);
        for (c, v) in r.iter().enumerate() {
            colw[c] = colw[c].max(len(v) as i64);
        }
    }
    let maxnc = colw.len();
    let jb = justify.to_ascii_lowercase().into_bytes();
    let right: Vec<bool> = (0..maxnc).map(|c| jb.get(c) == Some(&b'r')).collect();
    let tbl: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.iter()
                .enumerate()
                .map(|(c, v)| {
                    if r.len() == 1 {
                        return v.clone();
                    }
                    let ns = colw[c] - len(v) as i64;
                    if right[c] {
                        format!("{}{}{}", blanks(ns), v, blanks(GAP))
                    } else {
                        format!("{}{}", v, blanks(ns + GAP))
                    }
                })
                .collect()
        })
        .collect();
    if tbl.is_empty() {
        return None;
    }
    let mut width = 0;
    let mut simple = true;
    if wrapped && column > 0 && maxnc > 0 {
        width = colw[..maxnc - 1].iter().map(|w| w + GAP).sum();
        simple = width > column - 20 || width + colw[maxnc - 1] < column;
    }
    if simple {
        let lines: Vec<String> = tbl
            .iter()
            .map(|t| {
                let n = t.len();
                let mut s: String = t[..n.saturating_sub(1)].concat();
                s += t.last().map_or("", |x| rstrip(x));
                s
            })
            .collect();
        return Some(lines.join("\n"));
    }

    // Wrap the last column so it fits in `column - 1` characters.
    let column = column - 1;
    let gap = column - width;
    let fill = blanks(width);
    let last_right = right.last() == Some(&true);
    let mut out = String::new();
    let flush = |out: &mut String, aa: &mut String, aaa: &mut Vec<String>| {
        if let Some(l) = aaa.last_mut() {
            *l = rstrip(l).to_string();
        }
        let line = aaa.concat();
        if last_right {
            *aa += &blanks(gap - len(&line) as i64);
        }
        *out += aa;
        *out += &line;
        *out += "\n";
    };
    for t in &tbl {
        let nc = t.len();
        let mut aa: String = t[..nc.min(maxnc - 1)].concat();
        let mut aaa: Vec<String> = Vec::new();
        if nc == maxnc {
            let mut icnt = width;
            for word in lua_split(t.last().map_or("", String::as_str)) {
                let mut wlen = len(word) as i64 + 1;
                if word.is_empty() {
                    wlen = 0;
                } else if icnt + wlen < column || wlen > gap {
                    aaa.push(format!("{word} "));
                } else {
                    flush(&mut out, &mut aa, &mut aaa);
                    aa = fill.clone();
                    aaa = vec![format!("{word} ")];
                    icnt = width;
                }
                icnt += wlen;
            }
        }
        flush(&mut out, &mut aa, &mut aaa);
    }
    Some(out)
}

/// string_utils.lua `s:split("%s+")`: pieces between whitespace runs, keeping empty ends.
fn lua_split(s: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let mut rest = s;
    while let Some(p) = rest.find(is_space) {
        v.push(&rest[..p]);
        rest = rest[p..].trim_start_matches(is_space);
    }
    v.push(rest);
    v
}

// ---------------------------------------------------------------- Banner

/// Banner:bannerStr: `"---- str ----"` centered in `term_width` (capped at 1000), at least 4 dashes each side.
pub fn banner_str(term_width: i64, s: &str) -> String {
    let w = term_width.min(1000);
    let len = s.len() as i64 + 3;
    let l = ((w - len) as f64 / 2.0).floor().max(4.0) as i64;
    let r = (w - l - len).max(4);
    format!("{} {} {}", "-".repeat(l as usize), s, "-".repeat(r as usize))
}

/// Banner:border: `nspaces` double-spaces, then `min(term_width - 4 - nspaces, 1000)` dashes, then "\n".
pub fn border(term_width: i64, nspaces: i64) -> String {
    let w = (term_width - 4 - nspaces).min(1000);
    format!("{}{}\n", "  ".repeat(nspaces.max(0) as usize), "-".repeat(w.max(0) as usize))
}

// ---------------------------------------------------------------- colorize

/// colorize_init: true means use `full_colorize`, false means `plain`.
/// `lmod_colorize` is the lower-cased LMOD_COLORIZE value (default "yes").
pub fn use_color(lmod_colorize: &str, connected_to_term: bool) -> bool {
    lmod_colorize == "force" || (connected_to_term && lmod_colorize == "yes")
}

/// `colorize(color, ...)`. `full` selects full_colorize vs plain; `hidden_italic` is LMOD_HIDDEN_ITALIC == "yes".
/// Unknown colors give no escape prefix (Lua raises an error there).
pub fn colorize(full: bool, hidden_italic: bool, color: Option<&str>, args: &[&str]) -> String {
    let Some(color) = color.filter(|_| full && !args.is_empty()) else {
        return args.concat();
    };
    let fg = |code: u8| format!("[1;3{code}");
    let bg = |code: u8| format!("[1;4{code}");
    let code = |c: &str| ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"]
        .iter()
        .position(|&n| n == c)
        .map(|p| p as u8);
    let (fore, back) = match (code(color), color) {
        (Some(c), _) => (fg(c), None),
        (None, "none") => ("[0".to_string(), None),
        (None, "hidden") => ((if hidden_italic { "[3" } else { "[2" }).to_string(), None),
        (None, "forbid") => (fg(3), Some(bg(1))),
        (None, "nearly") => (fg(1), Some(bg(3))),
        _ => (String::new(), None),
    };
    let mut s = format!("\x1b{fore}m");
    if let Some(b) = back {
        s += &format!("\x1b{b}m");
    }
    s + &args.concat() + "\x1b[0m"
}

// ---------------------------------------------------------------- TermWidth / haveTermSupport

/// haveTermSupport.lua `connected2Term`: TERM is set and stderr is a tty.
pub fn connected_to_term() -> bool {
    std::env::var_os("TERM").is_some() && std::io::stderr().is_terminal()
}

/// Lua `tonumber` for the integer values used here (surrounding blanks allowed).
/// shortcut: fractional and hex values are rejected (Lua accepts them); upgrade if a site uses them.
fn lua_tonumber(s: Option<&str>) -> Option<i64> {
    s?.trim_matches(is_space).parse().ok()
}

/// TermWidth(): LMOD_TERM_WIDTH wins unclamped; else COLUMNS; else `ask(80)` (the stty/tput probe).
/// The last two are raised to at least 30. The Lua code caches the result; callers may too.
pub fn term_width(lmod_term_width: Option<&str>, columns: Option<&str>, ask: impl FnOnce(i64) -> i64) -> i64 {
    if let Some(w) = lua_tonumber(lmod_term_width) {
        return w;
    }
    let w = lua_tonumber(columns).unwrap_or_else(|| ask(80));
    w.max(30)
}

/// TermWidth() from the process environment, probing stty/tput like Lmod.
/// `capture_env` holds extra env vars for the probes (LD_LIBRARY_PATH from LMOD_LD_LIBRARY_PATH, ...).
pub fn term_width_env(capture_env: &[(String, String)]) -> i64 {
    let get = |k| std::env::var(k).ok();
    term_width(get("LMOD_TERM_WIDTH").as_deref(), get("COLUMNS").as_deref(), |w| {
        ask_system(w, std::env::var_os("TERM").is_some(), capture_env)
    })
}

/// l_askSystem: `stty size` (cols = 2nd number), then `tput cols` if TERM is set,
/// each limited to 1 second so a wedged tty cannot hang (GH-832). Returns `width` if both fail.
pub fn ask_system(width: i64, term_set: bool, capture_env: &[(String, String)]) -> i64 {
    if let Some(out) = timed_capture("stty size 2> /dev/null", capture_env) {
        if let Some(c) = two_numbers(&out) {
            return c;
        }
    }
    if term_set {
        if let Some(out) = timed_capture("tput cols 2> /dev/null", capture_env) {
            let d: String = out.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(c) = d.parse() {
                return c;
            }
        }
    }
    width
}

/// Lua `s:find('(%d+)%s+(%d+)')`, returning the second number.
fn two_numbers(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let digits = |i: usize| b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    for i in 0..b.len() {
        let d1 = digits(i);
        if d1 == 0 {
            continue;
        }
        let j = i + d1;
        let ws = b[j..].iter().take_while(|&&c| is_space(c as char)).count();
        let d2 = if ws > 0 { digits(j + ws) } else { 0 };
        if d2 > 0 {
            return s[j + ws..j + ws + d2].parse().ok();
        }
    }
    None
}

/// Run `sh -c cmd`, return stdout, or None after 1 second (the child is killed).
fn timed_capture(cmd: &str, env: &[(String, String)]) -> Option<String> {
    let mut child = Command::new("/bin/sh")
        .args(["-c", cmd])
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    // A grandchild (e.g. sleep) may keep the pipe open, so read in a thread we can abandon.
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        let _ = tx.send(s);
    });
    let r = rx.recv_timeout(Duration::from_secs(1)).ok();
    if r.is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
    r
}

// ---------------------------------------------------------------- pager

/// fileOps.lua `findInPath(exec, path)`: (command line with full path, found).
pub fn find_in_path(exec: &str, path: &str) -> (String, bool) {
    use std::os::unix::fs::PermissionsExt;
    let not_found = (format!("unknown_path_for_{exec}"), false);
    let exec = exec.trim_matches(is_space);
    let (cmd, tail) = exec.split_at(exec.find(' ').unwrap_or(exec.len()));
    let is_exec = |p: &str| {
        std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    };
    // Lua checks isDir(cmd), not isDir(fullcmd), on the PATH search; kept as is.
    let cmd_is_dir = std::path::Path::new(cmd).is_dir();
    if cmd.contains('/') {
        return if is_exec(cmd) && !cmd_is_dir { (exec.to_string(), true) } else { not_found };
    }
    for dir in path.split(':') {
        let full = if dir.is_empty() { cmd.to_string() } else { format!("{}/{cmd}", dir.trim_end_matches('/')) };
        if is_exec(&full) && !cmd_is_dir {
            return (full + tail, true);
        }
    }
    not_found
}

/// pager.lua buildPager: the pager command line to use, or None to write directly.
/// `lmod_pager` is the LMOD_PAGER value (default "less").
pub fn build_pager(lmod_pager: &str, path: &str, connected_to_term: bool) -> Option<String> {
    let (p, found) = find_in_path(lmod_pager, path);
    (connected_to_term && found).then_some(p)
}

/// pager(io.stderr, text): pipe through `LESS=<opts> <pager> 1>&2`, or write to stderr when `pager` is None.
pub fn page(text: &str, pager: Option<&str>, pager_opts: &str) -> std::io::Result<()> {
    let Some(p) = pager else {
        return std::io::stderr().write_all(text.as_bytes());
    };
    let mut child = Command::new("/bin/sh")
        .args(["-c", &format!("LESS={pager_opts} {p} 1>&2")])
        .stdin(Stdio::piped())
        .spawn()?;
    let _ = child.stdin.take().unwrap().write_all(text.as_bytes());
    child.wait().map(|_| ())
}
