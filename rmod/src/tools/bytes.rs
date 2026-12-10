//! (new) Lossless byte strings in Rust `String`s.
//!
//! Lua strings are bytes, and Lmod passes env values, args and modulefile
//! text through untouched. Rmod keeps `String` internally, so each byte that
//! is not valid UTF-8 is stored as one char U+10FF80 + (byte - 0x80) (plane 16
//! private use). Valid input chars in that range are escaped the same way
//! (byte by byte), so `encode(&decode(b)) == b` for every `b`.
//! Decode at the inputs (env, args, Lua strings, files), encode at the
//! outputs (env, shell text, Lua strings).
//! Display widths (column_table::lua_len / length) count the encoded bytes,
//! so an escaped byte counts 1 like Lua's `#s`.
//! shortcut: an escaped byte is 4 bytes inside Rust, so a Lua pattern run in
//! Rust (tools/lua_pattern.rs) on such a value can differ from Lua; upgrade to
//! Vec<u8> values if a real case needs it.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

const BASE: u32 = 0x10FF00;

fn is_escape(c: char) -> bool {
    c as u32 >= BASE + 0x80
}

fn push_byte(s: &mut String, b: u8) {
    s.push(char::from_u32(BASE + b as u32).expect("plane 16 char"));
}

/// Bytes -> String, lossless.
pub fn decode(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) {
        if !s.chars().any(is_escape) {
            return s.to_string();
        }
    }
    let mut out = String::with_capacity(b.len());
    for chunk in b.utf8_chunks() {
        for c in chunk.valid().chars() {
            if is_escape(c) {
                let mut buf = [0u8; 4];
                c.encode_utf8(&mut buf).bytes().for_each(|x| push_byte(&mut out, x));
            } else {
                out.push(c);
            }
        }
        chunk.invalid().iter().for_each(|&x| push_byte(&mut out, x));
    }
    out
}

/// String -> the original bytes.
pub fn encode(s: &str) -> Cow<'_, [u8]> {
    if !s.chars().any(is_escape) {
        return Cow::Borrowed(s.as_bytes());
    }
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        if is_escape(c) {
            out.push((c as u32 - BASE) as u8);
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
    Cow::Owned(out)
}

pub fn decode_os(s: impl AsRef<OsStr>) -> String {
    decode(s.as_ref().as_bytes())
}

/// Drop-in for `std::env::var`: a present non-UTF-8 value is decoded, not an error.
pub fn var(name: impl AsRef<OsStr>) -> Result<String, std::env::VarError> {
    std::env::var_os(name).map(|v| decode_os(&v)).ok_or(std::env::VarError::NotPresent)
}

/// `std::env::set_var` with the original bytes.
pub fn set_var(name: impl AsRef<OsStr>, value: impl AsRef<str>) {
    std::env::set_var(name, os(value));
}

/// The original bytes as an OsString (command args, env values).
pub fn os(s: impl AsRef<str>) -> std::ffi::OsString {
    OsStr::from_bytes(&encode(s.as_ref())).into()
}

/// A file path with the original bytes, for `std::fs` calls.
pub fn path(s: impl AsRef<str>) -> std::path::PathBuf {
    os(s).into()
}

/// The command line, decoded.
pub fn args() -> Vec<String> {
    std::env::args_os().map(|a| decode_os(&a)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for b in [&b"plain"[..], b"/home/ren\xe9/bin", b"\xff\xfe", "caf\u{e9}".as_bytes(), "x\u{10FF9A}y".as_bytes(), b"\xf4\x8f\xbe"] {
            assert_eq!(&*encode(&decode(b)), b);
        }
        assert_eq!(decode(b"r\xe9").chars().count(), 2);
        assert!(matches!(encode("ok"), Cow::Borrowed(_)));
        // display width counts an escaped byte once, like Lua's #s
        assert_eq!(crate::tools::column_table::lua_len(&decode(b"a\xe9")), 2);
        assert_eq!(crate::tools::column_table::length(&decode(b"\x1b[1ma\xe9\x1b[0m")), 2);
    }

    #[test]
    fn var_keeps_non_utf8() {
        set_var("RMOD_BYTES_T", &decode(b"a\xe9"));
        assert_eq!(std::env::var_os("RMOD_BYTES_T").unwrap().as_bytes(), b"a\xe9");
        assert_eq!(encode(&var("RMOD_BYTES_T").unwrap()).as_ref(), b"a\xe9");
        assert!(var("RMOD_BYTES_T_UNSET").is_err());
    }
}
