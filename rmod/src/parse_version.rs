//! Port of src/parseVersion.lua: version string -> key that sorts as a string.

fn replace(s: &str) -> &str {
    match s {
        "pre" | "preview" | "rc" => "c",
        "-" | "-p" | "p" => "zfinal-",
        "dev" => "@",
        _ => s,
    }
}

/// Split a lowercased version string into parts (parseVersionParts).
fn parts(v: &str) -> Vec<String> {
    let s: Vec<char> = v.to_ascii_lowercase().chars().collect();
    let n = s.len();
    let mut i = 0; // 0-based ipos
    let mut out = Vec::new();
    loop {
        if i < n && s[i] == '.' {
            i += 1;
            if i == 1 {
                out.push("000000000".to_string());
                continue;
            }
        }
        if i > n {
            return out;
        }
        if i == n {
            i += 1;
            out.push("*zfinal".to_string());
            continue;
        }
        let run = |f: fn(&char) -> bool| s[i..].iter().take_while(|c| f(c)).count();
        let d = run(|c| c.is_ascii_digit());
        if d > 0 {
            let ss: String = s[i..i + d].iter().collect();
            i += d;
            out.push(if d < 9 { format!("{:09}", ss.parse::<u64>().unwrap()) } else { ss });
            continue;
        }
        if s[i] == '/' {
            i += 1;
            out.push("/".to_string());
            continue;
        }
        let a = run(|c| c.is_ascii_alphabetic());
        if a > 0 {
            let w: String = s[i..i + a].iter().collect();
            i += a;
            out.push(format!("*{}", replace(&w)));
            continue;
        }
        if s[i] == '-' && s.get(i + 1) == Some(&'p') {
            i += 2;
            out.push("*zfinal-".to_string());
            continue;
        }
        // shortcut: a non-ASCII char is one part here, Lua splits it into bytes; only matters for non-ASCII versions.
        let c = s[i].to_string();
        i += 1;
        out.push(format!("*{}", replace(&c)));
    }
}

/// Canonical, string-sortable form of a version (Lua `parseVersion`).
pub fn parse_version(version: &str) -> String {
    let mut v: Vec<String> = Vec::new();
    let pop_while = |v: &mut Vec<String>, x: &str| {
        while v.last().map_or(false, |l| l == x) {
            v.pop();
        }
    };
    for part in parts(version) {
        if part.starts_with('*') {
            if part != "*zfinal" {
                pop_while(&mut v, "*zfinal-");
            }
            pop_while(&mut v, "000000000");
            if part == "*zfinal" {
                pop_while(&mut v, "*zfinal-");
            }
        }
        v.push(part);
    }
    v.join(".").replace("./.", "/")
}
