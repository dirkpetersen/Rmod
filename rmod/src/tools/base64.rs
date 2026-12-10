//! Port of tools/base64.lua (URL-safe alphabet '-' '_', '=' padding).

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `encode64(data)`
pub fn encode64(data: &str) -> String {
    let mut out = String::new();
    for c in data.as_bytes().chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// `decode64(data)`; also takes '+' and '/' (old _ModuleTable_ values).
pub fn decode64(data: &str) -> String {
    let val = |c: u8| match c {
        b'+' => Some(62),
        b'/' => Some(63),
        _ => B64.iter().position(|&x| x == c).map(|p| p as u32),
    };
    let mut out = Vec::new();
    for g in data.as_bytes().chunks(4) {
        let v: Vec<Option<u32>> = (0..4).map(|i| g.get(i).and_then(|&c| val(c))).collect();
        let (a, b) = (v[0].unwrap_or(0), v[1].unwrap_or(0));
        out.push((a << 2 | b >> 4) as u8);
        if let Some(c) = v[2] {
            out.push(((b << 4 | c >> 2) & 255) as u8);
            if let Some(d) = v[3] {
                out.push(((c << 6 | d) & 255) as u8);
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        for s in ["", "a", "ab", "abc", "_ModuleTable_={x=1}", "ü€"] {
            assert_eq!(super::decode64(&super::encode64(s)), s);
        }
        assert_eq!(super::encode64("ab?"), "YWI_");
    }
}
