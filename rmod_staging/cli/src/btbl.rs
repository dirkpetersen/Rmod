//! Port of tools/BeautifulTbl.lua (left justified columns only).

fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// Lua `s:split("%s+")`: pieces between whitespace runs, empty ends kept.
fn split_ws(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if is_ws(c) {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            while let Some(&(j, d)) = it.peek() {
                if !is_ws(d) {
                    break;
                }
                end = j + d.len_utf8();
                it.next();
            }
            start = end;
        }
    }
    out.push(&s[start..]);
    out
}

fn rtrim(s: &str) -> String {
    s.trim_end_matches(is_ws).to_string()
}

/// Build the table. `column` is the wrap width (0 = no wrap), `len` measures
/// display length (Lua default: byte length). None for an empty table.
pub fn beautiful_tbl(rows: &[Vec<String>], column: isize, wrapped: bool, len: fn(&str) -> usize) -> Option<String> {
    const GAP: usize = 2;
    let mut cnt: Vec<usize> = Vec::new();
    for r in rows.iter().filter(|r| r.len() > 1) {
        for (i, v) in r.iter().enumerate() {
            if i == cnt.len() {
                cnt.push(0);
            }
            cnt[i] = cnt[i].max(len(v));
        }
    }
    let tt: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            if r.len() == 1 {
                return r.clone();
            }
            r.iter().enumerate().map(|(i, v)| format!("{}{}", v, " ".repeat(cnt[i] - len(v) + GAP))).collect()
        })
        .collect();
    if tt.is_empty() {
        return None;
    }
    let maxnc = cnt.len();
    let mut width = 0;
    let mut simple = true;
    if wrapped && column > 0 && maxnc > 0 {
        width = cnt[..maxnc - 1].iter().map(|c| c + GAP).sum::<usize>();
        let w = width as isize;
        simple = w > column - 20 || w + (cnt[maxnc - 1] as isize) < column;
    }
    if simple {
        let lines: Vec<String> = tt
            .iter()
            .map(|t| {
                let mut t = t.clone();
                if let Some(l) = t.last_mut() {
                    *l = rtrim(l);
                }
                t.concat()
            })
            .collect();
        return Some(lines.join("\n"));
    }

    let column = column - 1;
    let gap = column - width as isize;
    let fill = " ".repeat(width);
    let mut a = String::new();
    for t in &tt {
        let nc = t.len();
        let mut aa: String = t[..nc.min(maxnc - 1)].concat();
        let mut aaa: Vec<String> = Vec::new();
        if nc == maxnc {
            let mut icnt = width as isize;
            for word in split_ws(&t[nc - 1]) {
                let mut wlen = len(word) as isize + 1;
                if word.is_empty() {
                    wlen = 0;
                } else if icnt + wlen < column || wlen > gap {
                    aaa.push(format!("{} ", word));
                } else {
                    if let Some(l) = aaa.last_mut() {
                        *l = rtrim(l);
                    }
                    a += &format!("{}{}\n", aa, aaa.concat());
                    aa = fill.clone();
                    aaa = vec![format!("{} ", word)];
                    icnt = width as isize;
                }
                icnt += wlen;
            }
        }
        if let Some(l) = aaa.last_mut() {
            *l = rtrim(l);
        }
        a += &format!("{}{}\n", aa, aaa.concat());
    }
    Some(a)
}
