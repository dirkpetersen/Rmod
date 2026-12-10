//! Lua 5.1 patterns (port of the matcher in lstrlib.c): `find`, `match`,
//! `gmatch` and `gsub` on byte strings. Lmod code is full of Lua patterns;
//! porting each by hand to Rust regexes risks small behavior changes, so the
//! port calls these instead. omnilua has the same engine but does not export it.

const L_ESC: u8 = b'%';
const MAXCCALLS: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub enum Cap {
    Str(String),
    /// Position capture `()`: 1-based index.
    Pos(usize),
}

impl Cap {
    pub fn as_str(&self) -> String {
        match self {
            Cap::Str(s) => s.clone(),
            Cap::Pos(p) => p.to_string(),
        }
    }
}

#[derive(Clone, Copy)]
enum CapLen {
    Len(usize),
    Unclosed,
    Position,
}

struct MS<'a> {
    src: &'a [u8],
    pat: &'a [u8],
    level: usize,
    capture: Vec<(usize, CapLen)>,
    depth: usize,
}

fn class_end(ms: &MS, mut p: usize) -> usize {
    let c = ms.pat[p];
    p += 1;
    if c == L_ESC {
        assert!(p < ms.pat.len(), "malformed pattern (ends with '%')");
        return p + 1;
    }
    if c == b'[' {
        if p < ms.pat.len() && ms.pat[p] == b'^' {
            p += 1;
        }
        loop {
            assert!(p < ms.pat.len(), "malformed pattern (missing ']')");
            let c = ms.pat[p];
            p += 1;
            if c == L_ESC && p < ms.pat.len() {
                p += 1;
            }
            if p < ms.pat.len() && ms.pat[p] == b']' {
                return p + 1;
            }
            if p >= ms.pat.len() {
                panic!("malformed pattern (missing ']')");
            }
        }
    }
    p
}

fn match_class(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        b'z' => c == 0,
        _ => return cl == c,
    };
    if cl.is_ascii_uppercase() {
        !res
    } else {
        res
    }
}

fn match_bracket_class(ms: &MS, c: u8, mut p: usize, ec: usize) -> bool {
    let mut sig = true;
    if ms.pat[p + 1] == b'^' {
        sig = false;
        p += 1;
    }
    p += 1;
    while p < ec {
        if ms.pat[p] == L_ESC {
            p += 1;
            if match_class(c, ms.pat[p]) {
                return sig;
            }
        } else if p + 2 < ec && ms.pat[p + 1] == b'-' {
            if ms.pat[p] <= c && c <= ms.pat[p + 2] {
                return sig;
            }
            p += 2;
        } else if ms.pat[p] == c {
            return sig;
        }
        p += 1;
    }
    !sig
}

fn single_match(ms: &MS, s: usize, p: usize, ep: usize) -> bool {
    if s >= ms.src.len() {
        return false;
    }
    let c = ms.src[s];
    match ms.pat[p] {
        b'.' => true,
        L_ESC => match_class(c, ms.pat[p + 1]),
        b'[' => match_bracket_class(ms, c, p, ep - 1),
        pc => pc == c,
    }
}

fn do_match(ms: &mut MS, mut s: usize, mut p: usize) -> Option<usize> {
    ms.depth += 1;
    assert!(ms.depth <= MAXCCALLS, "pattern too complex");
    let r = loop {
        if p == ms.pat.len() {
            break Some(s);
        }
        match ms.pat[p] {
            b'(' => {
                break if p + 1 < ms.pat.len() && ms.pat[p + 1] == b')' {
                    start_capture(ms, s, p + 2, CapLen::Position)
                } else {
                    start_capture(ms, s, p + 1, CapLen::Unclosed)
                };
            }
            b')' => break end_capture(ms, s, p + 1),
            L_ESC if p + 1 < ms.pat.len() && ms.pat[p + 1] == b'b' => {
                match match_balance(ms, s, p + 2) {
                    Some(ns) => {
                        s = ns;
                        p += 4;
                        continue;
                    }
                    None => break None,
                }
            }
            L_ESC if p + 1 < ms.pat.len() && ms.pat[p + 1] == b'f' => {
                p += 2;
                assert!(p < ms.pat.len() && ms.pat[p] == b'[', "missing '[' after '%f' in pattern");
                let ep = class_end(ms, p);
                let prev = if s == 0 { 0 } else { ms.src[s - 1] };
                let cur = if s < ms.src.len() { ms.src[s] } else { 0 };
                if !match_bracket_class(ms, prev, p, ep - 1) && match_bracket_class(ms, cur, p, ep - 1) {
                    p = ep;
                    continue;
                }
                break None;
            }
            L_ESC if p + 1 < ms.pat.len() && ms.pat[p + 1].is_ascii_digit() => {
                match match_capture(ms, s, ms.pat[p + 1]) {
                    Some(ns) => {
                        s = ns;
                        p += 2;
                        continue;
                    }
                    None => break None,
                }
            }
            b'$' if p + 1 == ms.pat.len() => {
                break if s == ms.src.len() { Some(s) } else { None };
            }
            _ => {
                let ep = class_end(ms, p);
                let m = single_match(ms, s, p, ep);
                let next = ms.pat.get(ep).copied();
                match next {
                    Some(b'?') => {
                        if m {
                            if let Some(r) = do_match(ms, s + 1, ep + 1) {
                                break Some(r);
                            }
                        }
                        p = ep + 1;
                        continue;
                    }
                    Some(b'*') => break max_expand(ms, s, p, ep),
                    Some(b'+') => break if m { max_expand(ms, s + 1, p, ep) } else { None },
                    Some(b'-') => break min_expand(ms, s, p, ep),
                    _ => {
                        if !m {
                            break None;
                        }
                        s += 1;
                        p = ep;
                        continue;
                    }
                }
            }
        }
    };
    ms.depth -= 1;
    r
}

fn max_expand(ms: &mut MS, s: usize, p: usize, ep: usize) -> Option<usize> {
    let mut i = 0;
    while single_match(ms, s + i, p, ep) {
        i += 1;
    }
    loop {
        if let Some(r) = do_match(ms, s + i, ep + 1) {
            return Some(r);
        }
        if i == 0 {
            return None;
        }
        i -= 1;
    }
}

fn min_expand(ms: &mut MS, mut s: usize, p: usize, ep: usize) -> Option<usize> {
    loop {
        if let Some(r) = do_match(ms, s, ep + 1) {
            return Some(r);
        }
        if single_match(ms, s, p, ep) {
            s += 1;
        } else {
            return None;
        }
    }
}

fn start_capture(ms: &mut MS, s: usize, p: usize, what: CapLen) -> Option<usize> {
    ms.capture.truncate(ms.level);
    ms.capture.push((s, what));
    ms.level += 1;
    let r = do_match(ms, s, p);
    if r.is_none() {
        ms.level -= 1;
    }
    r
}

fn end_capture(ms: &mut MS, s: usize, p: usize) -> Option<usize> {
    let l = (0..ms.level)
        .rev()
        .find(|&i| matches!(ms.capture[i].1, CapLen::Unclosed))
        .expect("invalid pattern capture");
    ms.capture[l].1 = CapLen::Len(s - ms.capture[l].0);
    let r = do_match(ms, s, p);
    if r.is_none() {
        ms.capture[l].1 = CapLen::Unclosed;
    }
    r
}

fn match_balance(ms: &MS, s: usize, p: usize) -> Option<usize> {
    assert!(p + 1 < ms.pat.len(), "missing arguments to '%b'");
    if s >= ms.src.len() || ms.src[s] != ms.pat[p] {
        return None;
    }
    let (b, e) = (ms.pat[p], ms.pat[p + 1]);
    let mut cont = 1;
    let mut i = s + 1;
    while i < ms.src.len() {
        let c = ms.src[i];
        if c == e {
            cont -= 1;
            if cont == 0 {
                return Some(i + 1);
            }
        } else if c == b {
            cont += 1;
        }
        i += 1;
    }
    None
}

fn match_capture(ms: &MS, s: usize, l: u8) -> Option<usize> {
    let l = (l - b'1') as usize;
    let (start, len) = match ms.capture.get(l) {
        Some((st, CapLen::Len(n))) if l < ms.level => (*st, *n),
        _ => panic!("invalid capture index"),
    };
    if ms.src.len() - s >= len && ms.src[start..start + len] == ms.src[s..s + len] {
        Some(s + len)
    } else {
        None
    }
}

fn get_capture(ms: &MS, i: usize, s: usize, e: usize) -> Cap {
    if i >= ms.level {
        assert!(i == 0, "invalid capture index");
        return Cap::Str(String::from_utf8_lossy(&ms.src[s..e]).into_owned());
    }
    match ms.capture[i] {
        (st, CapLen::Position) => Cap::Pos(st + 1),
        (st, CapLen::Len(n)) => Cap::Str(String::from_utf8_lossy(&ms.src[st..st + n]).into_owned()),
        (_, CapLen::Unclosed) => panic!("unfinished capture"),
    }
}

fn captures(ms: &MS, s: usize, e: usize, whole_if_none: bool) -> Vec<Cap> {
    let n = if ms.level == 0 && whole_if_none { 1 } else { ms.level };
    (0..n).map(|i| get_capture(ms, i, s, e)).collect()
}

fn new_ms<'a>(src: &'a [u8], pat: &'a [u8]) -> MS<'a> {
    MS { src, pat, level: 0, capture: Vec::new(), depth: 0 }
}

/// Lua `init` argument to a 0-based start (None if past the end).
fn start_pos(len: usize, init: i64) -> Option<usize> {
    let i = if init > 0 {
        init as usize - 1
    } else if init == 0 || (-init) as usize > len {
        0
    } else {
        len - (-init) as usize
    };
    if i > len {
        None
    } else {
        Some(i)
    }
}

/// `s:find(pat, init, plain)`: 1-based (start, end) and captures.
pub fn find(s: &str, pat: &str, init: i64, plain: bool) -> Option<(usize, usize, Vec<Cap>)> {
    let src = s.as_bytes();
    let p = pat.as_bytes();
    let init = start_pos(src.len(), init)?;
    if plain || !p.iter().any(|c| b"^$*+?.([%-".contains(c)) {
        let pos = if p.is_empty() {
            Some(0)
        } else {
            src[init..].windows(p.len()).position(|w| w == p)
        };
        return pos.map(|i| (init + i + 1, init + i + p.len(), vec![]));
    }
    let (anchor, pat0) = if p.first() == Some(&b'^') { (true, 1) } else { (false, 0) };
    let mut s1 = init;
    loop {
        let mut ms = new_ms(src, &p[pat0..]);
        if let Some(e) = do_match(&mut ms, s1, 0) {
            return Some((s1 + 1, e, captures(&ms, s1, e, false)));
        }
        s1 += 1;
        if anchor || s1 > src.len() {
            return None;
        }
    }
}

/// `s:match(pat, init)`: captures (or the whole match).
pub fn lmatch(s: &str, pat: &str, init: i64) -> Option<Vec<Cap>> {
    let src = s.as_bytes();
    let p = pat.as_bytes();
    let init = start_pos(src.len(), init)?;
    let (anchor, pat0) = if p.first() == Some(&b'^') { (true, 1) } else { (false, 0) };
    let mut s1 = init;
    loop {
        let mut ms = new_ms(src, &p[pat0..]);
        if let Some(e) = do_match(&mut ms, s1, 0) {
            return Some(captures(&ms, s1, e, true));
        }
        s1 += 1;
        if anchor || s1 > src.len() {
            return None;
        }
    }
}

/// First capture of `s:match(pat)` as a string.
pub fn match1(s: &str, pat: &str) -> Option<String> {
    lmatch(s, pat, 1).map(|c| c[0].as_str())
}

/// `s:gmatch(pat)` collected: one Vec of captures per match (Lua 5.1 rules,
/// so an empty match right after a non-empty one is allowed).
pub fn gmatch(s: &str, pat: &str) -> Vec<Vec<Cap>> {
    let src = s.as_bytes();
    let p = pat.as_bytes();
    let mut out = Vec::new();
    let mut s1 = 0;
    while s1 <= src.len() {
        let mut ms = new_ms(src, p);
        match do_match(&mut ms, s1, 0) {
            Some(e) => {
                out.push(captures(&ms, s1, e, true));
                s1 = if e == s1 { e + 1 } else { e };
            }
            None => s1 += 1,
        }
    }
    out
}

/// `s:gsub(pat, repl, max_n)` where repl is a function of (whole match, captures).
/// Returning `None` keeps the original match (Lua: nil/false result).
pub fn gsub_fn(s: &str, pat: &str, max_n: Option<usize>, mut f: impl FnMut(&str, &[Cap]) -> Option<String>) -> (String, usize) {
    let src = s.as_bytes();
    let p = pat.as_bytes();
    let (anchor, pat0) = if p.first() == Some(&b'^') { (true, 1) } else { (false, 0) };
    let max_n = max_n.unwrap_or(usize::MAX);
    let mut out: Vec<u8> = Vec::with_capacity(src.len());
    let mut s1 = 0;
    let mut n = 0;
    while n < max_n {
        let mut ms = new_ms(src, &p[pat0..]);
        let e = do_match(&mut ms, s1, 0);
        if let Some(e) = e {
            n += 1;
            let caps = captures(&ms, s1, e, true);
            let whole = String::from_utf8_lossy(&src[s1..e]);
            match f(&whole, &caps) {
                Some(r) => out.extend_from_slice(r.as_bytes()),
                None => out.extend_from_slice(&src[s1..e]),
            }
        }
        match e {
            Some(e) if e > s1 => s1 = e,
            _ => {
                if s1 < src.len() {
                    out.push(src[s1]);
                    s1 += 1;
                } else {
                    break;
                }
            }
        }
        if anchor {
            break;
        }
    }
    out.extend_from_slice(&src[s1.min(src.len())..]);
    (String::from_utf8_lossy(&out).into_owned(), n)
}

/// `gsub_fn` on raw bytes: Lua strings are bytes, and a capture such as
/// `([^*])` can hold half of a UTF-8 char, which `gsub_fn` would turn into U+FFFD.
/// `f(whole, captures)`; a position capture is given as its decimal text.
pub fn gsub_bytes_fn(src: &[u8], pat: &str, max_n: Option<usize>, mut f: impl FnMut(&[u8], &[Vec<u8>]) -> Option<Vec<u8>>) -> (Vec<u8>, usize) {
    let p = pat.as_bytes();
    let (anchor, pat0) = if p.first() == Some(&b'^') { (true, 1) } else { (false, 0) };
    let max_n = max_n.unwrap_or(usize::MAX);
    let mut out: Vec<u8> = Vec::with_capacity(src.len());
    let mut s1 = 0;
    let mut n = 0;
    while n < max_n {
        let mut ms = new_ms(src, &p[pat0..]);
        let e = do_match(&mut ms, s1, 0);
        if let Some(e) = e {
            n += 1;
            let k = if ms.level == 0 { 1 } else { ms.level };
            let caps: Vec<Vec<u8>> = (0..k)
                .map(|i| {
                    if i >= ms.level {
                        return src[s1..e].to_vec();
                    }
                    match ms.capture[i] {
                        (st, CapLen::Position) => (st + 1).to_string().into_bytes(),
                        (st, CapLen::Len(l)) => src[st..st + l].to_vec(),
                        (_, CapLen::Unclosed) => panic!("unfinished capture"),
                    }
                })
                .collect();
            match f(&src[s1..e], &caps) {
                Some(r) => out.extend_from_slice(&r),
                None => out.extend_from_slice(&src[s1..e]),
            }
        }
        match e {
            Some(e) if e > s1 => s1 = e,
            _ => {
                if s1 < src.len() {
                    out.push(src[s1]);
                    s1 += 1;
                } else {
                    break;
                }
            }
        }
        if anchor {
            break;
        }
    }
    out.extend_from_slice(&src[s1.min(src.len())..]);
    (out, n)
}

/// `s:gsub(pat, repl)` with a string replacement (`%0`..`%9`, `%%`).
pub fn gsub(s: &str, pat: &str, repl: &str) -> String {
    gsub_n(s, pat, repl, None).0
}

/// `s:gsub(pat, repl, max_n)` returning the count too.
pub fn gsub_n(s: &str, pat: &str, repl: &str, max_n: Option<usize>) -> (String, usize) {
    let r = repl.as_bytes();
    gsub_fn(s, pat, max_n, |whole, caps| {
        let mut o = Vec::new();
        let mut i = 0;
        while i < r.len() {
            if r[i] == L_ESC && i + 1 < r.len() {
                i += 1;
                let d = r[i];
                if d.is_ascii_digit() {
                    let c = if d == b'0' { whole.to_string() } else { caps[(d - b'1') as usize].as_str() };
                    o.extend_from_slice(c.as_bytes());
                } else {
                    o.push(d);
                }
            } else {
                o.push(r[i]);
            }
            i += 1;
        }
        Some(String::from_utf8_lossy(&o).into_owned())
    })
}

/// `pcall(string.match, s, pat, init)`: Err(message) for a malformed pattern
/// (needed where Lmod builds a pattern from user text).
// shortcut: the matcher panics on bad patterns, so this catches the panic
// with the panic hook silenced; switch to a Result-based matcher if it is hot.
pub fn try_lmatch(s: &str, pat: &str, init: i64) -> Result<Option<Vec<Cap>>, String> {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = std::panic::catch_unwind(|| lmatch(s, pat, init));
    std::panic::set_hook(prev);
    r.map_err(|e| {
        e.downcast_ref::<&str>().map(|m| m.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_and_match() {
        assert_eq!(find("hello world", "o w", 1, false).map(|t| (t.0, t.1)), Some((5, 7)));
        assert_eq!(find("a.b", ".", 1, true).map(|t| (t.0, t.1)), Some((2, 2)));
        assert_eq!(match1("gcc/12.3.0", "^([^/]+)/"), Some("gcc".into()));
        assert_eq!(match1("  x ", "^%s*(.-)%s*$"), Some("x".into()));
        assert_eq!(lmatch("abc", "()b", 1), Some(vec![Cap::Pos(2)]));
        assert!(find("abc", "^b", 1, false).is_none());
        assert_eq!(match1("f(a(b)c)", "%b()"), Some("(a(b)c)".into()));
        assert_eq!(match1("THE (quick) fox", "%f[%a]%a+"), Some("THE".into()));
        assert_eq!(try_lmatch("ab", "a(b", 1), Err("unfinished capture".into()));
        assert_eq!(try_lmatch("ab", "a", 1), Ok(Some(vec![Cap::Str("a".into())])));
    }

    #[test]
    fn gsub_cases() {
        assert_eq!(gsub("a//b///c/", "//+", "/"), "a/b/c/");
        assert_eq!(gsub("a/b/", "/$", ""), "a/b");
        assert_eq!(gsub("hello", "", "-"), "-h-e-l-l-o-");
        assert_eq!(gsub("abc", "%w", "%0%0"), "aabbcc");
        assert_eq!(gsub("ab", "(a)b", "%0%1"), "aba");
        assert_eq!(gsub("a.b", "[%-%.]", "%%%0"), "a%.b");
        assert_eq!(gsub("hello world", "(o)", "[%1]"), "hell[o] w[o]rld");
        assert_eq!(gsub_n("aaa", "a", "b", Some(2)), ("bba".into(), 2));
        assert_eq!(gsub("::a::", "^:+", ""), "a::");
    }

    #[test]
    fn gmatch_split() {
        let v: Vec<String> = gmatch("a b  c", "%S+").into_iter().map(|c| c[0].as_str()).collect();
        assert_eq!(v, ["a", "b", "c"]);
    }
}
