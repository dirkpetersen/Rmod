//! Port of the Lua 5.1 pattern matcher (lstrlib.c). The Lua code builds one pattern
//! at run time from user text, so only a real Lua matcher gives the same results and errors.

const MAXCAP: usize = 32;

#[derive(Clone, Copy, PartialEq)]
enum Cap {
    Unfinished,
    Position,
    Len(usize),
}

type R<T> = Result<T, String>;

struct Ms<'a> {
    src: &'a [u8],
    pat: &'a [u8],
    level: usize,
    cap: [(usize, Cap); MAXCAP],
}

fn is_space(c: u8) -> bool {
    c == b' ' || (9..=13).contains(&c)
}

fn match_class(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => is_space(c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        b'z' => c == 0,
        _ => return cl == c,
    };
    if cl.is_ascii_lowercase() { res } else { !res }
}

impl<'a> Ms<'a> {
    // C strings end in '\0': reading past the end gives 0.
    fn p(&self, i: usize) -> u8 {
        *self.pat.get(i).unwrap_or(&0)
    }

    fn class_end(&self, mut p: usize) -> R<usize> {
        let c = self.p(p);
        p += 1;
        if c == b'%' {
            if self.p(p) == 0 {
                return Err("malformed pattern (ends with '%')".into());
            }
            return Ok(p + 1);
        }
        if c == b'[' {
            if self.p(p) == b'^' {
                p += 1;
            }
            loop {
                if self.p(p) == 0 {
                    return Err("malformed pattern (missing ']')".into());
                }
                p += 1;
                if self.p(p - 1) == b'%' && self.p(p) != 0 {
                    p += 1;
                }
                if self.p(p) == b']' {
                    break;
                }
            }
            return Ok(p + 1);
        }
        Ok(p)
    }

    fn bracket(&self, c: u8, mut p: usize, ec: usize) -> bool {
        let mut sig = true;
        if self.p(p + 1) == b'^' {
            sig = false;
            p += 1;
        }
        loop {
            p += 1;
            if p >= ec {
                break;
            }
            if self.p(p) == b'%' {
                p += 1;
                if match_class(c, self.p(p)) {
                    return sig;
                }
            } else if self.p(p + 1) == b'-' && p + 2 < ec {
                p += 2;
                if self.p(p - 2) <= c && c <= self.p(p) {
                    return sig;
                }
            } else if self.p(p) == c {
                return sig;
            }
        }
        !sig
    }

    fn single(&self, s: usize, p: usize, ep: usize) -> bool {
        if s >= self.src.len() {
            return false;
        }
        let c = self.src[s];
        match self.p(p) {
            b'.' => true,
            b'%' => match_class(c, self.p(p + 1)),
            b'[' => self.bracket(c, p, ep - 1),
            pc => pc == c,
        }
    }

    fn do_match(&mut self, mut s: usize, mut p: usize) -> R<Option<usize>> {
        loop {
            if p >= self.pat.len() {
                return Ok(Some(s));
            }
            match self.p(p) {
                b'(' => {
                    return if self.p(p + 1) == b')' {
                        self.start_capture(s, p + 2, Cap::Position)
                    } else {
                        self.start_capture(s, p + 1, Cap::Unfinished)
                    }
                }
                b')' => return self.end_capture(s, p + 1),
                b'%' if self.p(p + 1) == b'b' => {
                    let (b, e) = (self.p(p + 2), self.p(p + 3));
                    if b == 0 || e == 0 {
                        return Err("unbalanced pattern".into());
                    }
                    if s >= self.src.len() || self.src[s] != b {
                        return Ok(None);
                    }
                    let mut cont = 1;
                    let mut found = None;
                    while s + 1 < self.src.len() {
                        s += 1;
                        if self.src[s] == e {
                            cont -= 1;
                            if cont == 0 {
                                found = Some(s + 1);
                                break;
                            }
                        } else if self.src[s] == b {
                            cont += 1;
                        }
                    }
                    match found {
                        Some(ns) => s = ns,
                        None => return Ok(None),
                    }
                    p += 4;
                }
                b'%' if self.p(p + 1) == b'f' => {
                    p += 2;
                    if self.p(p) != b'[' {
                        return Err("missing '[' after '%f' in pattern".into());
                    }
                    let ep = self.class_end(p)?;
                    let prev = if s == 0 { 0 } else { self.src[s - 1] };
                    let cur = *self.src.get(s).unwrap_or(&0);
                    if self.bracket(prev, p, ep - 1) || !self.bracket(cur, p, ep - 1) {
                        return Ok(None);
                    }
                    p = ep;
                }
                b'%' if self.p(p + 1).is_ascii_digit() => {
                    let l = self.p(p + 1) as isize - b'1' as isize;
                    if l < 0 || l as usize >= self.level || self.cap[l as usize].1 == Cap::Unfinished {
                        return Err("invalid capture index".into());
                    }
                    let (init, len) = self.cap[l as usize];
                    let Cap::Len(len) = len else { return Ok(None) };
                    if self.src.len() - s >= len && self.src[init..init + len] == self.src[s..s + len] {
                        s += len;
                        p += 2;
                    } else {
                        return Ok(None);
                    }
                }
                b'$' if p + 1 == self.pat.len() => {
                    return Ok(if s == self.src.len() { Some(s) } else { None });
                }
                _ => {
                    let ep = self.class_end(p)?;
                    let m = self.single(s, p, ep);
                    match self.p(ep) {
                        b'?' => {
                            if m {
                                if let Some(r) = self.do_match(s + 1, ep + 1)? {
                                    return Ok(Some(r));
                                }
                            }
                            p = ep + 1;
                        }
                        b'*' => return self.max_expand(s, p, ep),
                        b'+' => return if m { self.max_expand(s + 1, p, ep) } else { Ok(None) },
                        b'-' => {
                            loop {
                                if let Some(r) = self.do_match(s, ep + 1)? {
                                    return Ok(Some(r));
                                }
                                if self.single(s, p, ep) {
                                    s += 1;
                                } else {
                                    return Ok(None);
                                }
                            }
                        }
                        _ => {
                            if !m {
                                return Ok(None);
                            }
                            s += 1;
                            p = ep;
                        }
                    }
                }
            }
        }
    }

    fn max_expand(&mut self, s: usize, p: usize, ep: usize) -> R<Option<usize>> {
        let mut i = 0;
        while self.single(s + i, p, ep) {
            i += 1;
        }
        loop {
            if let Some(r) = self.do_match(s + i, ep + 1)? {
                return Ok(Some(r));
            }
            if i == 0 {
                return Ok(None);
            }
            i -= 1;
        }
    }

    fn start_capture(&mut self, s: usize, p: usize, what: Cap) -> R<Option<usize>> {
        if self.level >= MAXCAP {
            return Err("too many captures".into());
        }
        self.cap[self.level] = (s, what);
        self.level += 1;
        let r = self.do_match(s, p)?;
        if r.is_none() {
            self.level -= 1;
        }
        Ok(r)
    }

    fn end_capture(&mut self, s: usize, p: usize) -> R<Option<usize>> {
        let l = (0..self.level)
            .rev()
            .find(|&l| self.cap[l].1 == Cap::Unfinished)
            .ok_or("invalid pattern capture")?;
        self.cap[l].1 = Cap::Len(s - self.cap[l].0);
        let r = self.do_match(s, p)?;
        if r.is_none() {
            self.cap[l].1 = Cap::Unfinished;
        }
        Ok(r)
    }

    /// Captures of a match from s to e; with no captures, the whole match.
    /// A position capture gives an empty slice (no caller uses its value).
    fn captures(&self, s: usize, e: usize) -> R<Vec<&'a [u8]>> {
        if self.level == 0 {
            return Ok(vec![&self.src[s..e]]);
        }
        self.cap[..self.level]
            .iter()
            .map(|&(init, c)| match c {
                Cap::Unfinished => Err("unfinished capture".to_string()),
                Cap::Position => Ok(&self.src[0..0]),
                Cap::Len(l) => Ok(&self.src[init..init + l]),
            })
            .collect()
    }
}

fn ms<'a>(src: &'a [u8], pat: &'a [u8]) -> Ms<'a> {
    // Lua 5.1 stops reading a pattern at the first '\0'.
    let end = pat.iter().position(|&c| c == 0).unwrap_or(pat.len());
    Ms { src, pat: &pat[..end], level: 0, cap: [(0, Cap::Unfinished); MAXCAP] }
}

/// string.match(src, pat): the captures of the first match, or None.
pub fn str_match<'a>(src: &'a [u8], pat: &'a [u8]) -> R<Option<Vec<&'a [u8]>>> {
    let anchor = pat.first() == Some(&b'^');
    let mut m = ms(src, if anchor { &pat[1..] } else { pat });
    let mut s1 = 0;
    loop {
        m.level = 0;
        if let Some(e) = m.do_match(s1, 0)? {
            return Ok(Some(m.captures(s1, e)?));
        }
        s1 += 1;
        if s1 > src.len() || anchor {
            return Ok(None);
        }
    }
}

/// string.gmatch(src, pat): the first capture (or whole match) of each match.
pub fn gmatch<'a>(src: &'a [u8], pat: &'a [u8]) -> R<Vec<&'a [u8]>> {
    let mut m = ms(src, pat);
    let mut out = Vec::new();
    let mut s = 0;
    while s <= src.len() {
        m.level = 0;
        match m.do_match(s, 0)? {
            Some(e) => {
                out.push(m.captures(s, e)?[0]);
                s = if e == s { e + 1 } else { e };
            }
            None => s += 1,
        }
    }
    Ok(out)
}

/// string.gsub(src, pat, function): f gets the captures and returns the replacement.
pub fn gsub(src: &[u8], pat: &[u8], mut f: impl FnMut(&[&[u8]]) -> Vec<u8>) -> R<Vec<u8>> {
    let anchor = pat.first() == Some(&b'^');
    let mut m = ms(src, if anchor { &pat[1..] } else { pat });
    let mut out = Vec::new();
    let mut s = 0;
    loop {
        m.level = 0;
        let e = m.do_match(s, 0)?;
        if let Some(e) = e {
            out.extend(f(&m.captures(s, e)?));
        }
        match e {
            Some(e) if e > s => s = e,
            _ if s < src.len() => {
                out.push(src[s]);
                s += 1;
            }
            _ => break,
        }
        if anchor {
            break;
        }
    }
    out.extend_from_slice(&src[s..]);
    Ok(out)
}
