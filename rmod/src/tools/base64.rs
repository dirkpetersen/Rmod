//! Port of tools/base64.lua (URL-safe alphabet with '=' padding).

const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `encode64(data)`
pub fn encode64(data: &str) -> String {
    let d = &*crate::tools::bytes::encode(data);
    let mut out = String::with_capacity(d.len().div_ceil(3) * 4);
    for spos in (0..d.len()).step_by(3) {
        let b = |i: usize| d.get(spos + i).copied().unwrap_or(0) as usize;
        let (b1, b2, b3) = (b(0), b(1), b(2));
        let left = d.len() - spos;
        out.push(CHARS[b1 >> 2] as char);
        out.push(CHARS[((b1 % 4) << 4) | (b2 >> 4)] as char);
        out.push(if left > 1 { CHARS[((b2 % 16) << 2) | (b3 >> 6)] as char } else { '=' });
        out.push(if left > 2 { CHARS[b3 % 64] as char } else { '=' });
    }
    out
}

fn val(c: Option<&u8>) -> Option<u32> {
    CHARS.iter().position(|x| Some(x) == c).map(|p| p as u32)
}

/// `decode64(data)`. Keeps the Lua quirk `lsh(c3,6) % 192`: a third byte
/// with both top bits set loses them (Lmod data is ASCII, so it never shows).
pub fn decode64(data: &str) -> String {
    let d = data.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(d.len() / 4 * 3);
    for dpos in (0..d.len()).step_by(4) {
        let c = |i: usize| val(d.get(dpos + i));
        // shortcut: Lua errors on a missing/invalid first or second char; Rmod uses 0.
        let (c1, c2) = (c(0).unwrap_or(0), c(1).unwrap_or(0));
        out.push((((c1 << 2) % 256) | (c2 >> 4)) as u8);
        if let Some(c3) = c(2) {
            out.push((((c2 << 4) % 256) | (c3 >> 2)) as u8);
            if let Some(c4) = c(3) {
                out.push(((((c3 << 6) % 256) % 192) | c4) as u8);
            }
        }
    }
    crate::tools::bytes::decode(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for s in ["", "a", "ab", "abc", "abcd", "_ModuleTable_={MTversion=3,}", "x?>~ü"] {
            assert_eq!(decode64(&encode64(s)), s, "{s}");
        }
    }

    #[test]
    fn matches_lua() {
        // Values from: lua -e 'b=require("base64"); print(b.encode64(...))' (Lua 5.1, tools/ on path).
        assert_eq!(encode64("hello world"), "aGVsbG8gd29ybGQ=");
        assert_eq!(encode64("?>?"), "Pz4_");
        assert_eq!(encode64("ab"), "YWI=");
        assert_eq!(decode64("YWI="), "ab");
    }
}
