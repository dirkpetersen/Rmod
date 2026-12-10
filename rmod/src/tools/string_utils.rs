//! Port of tools/string_utils.lua and tools/replaceStr.lua.
//! The Lua-visible versions (`string.split` etc. for site Lua) are installed
//! by lua/shims.rs.

use crate::tools::lua_pattern::{gmatch, gsub, gsub_fn, match1, Cap};

/// `string.escape`: escape Lua pattern magic characters.
pub fn escape(s: &str) -> String {
    gsub(s, "[%-%.%+%[%]%(%)%$%^%%%?%*]", "%%%0")
}

/// `string.split(s, pat)`: the pieces between matches of `pat` (default `%s+`).
/// Like the Lua iterator, an empty string gives one empty piece.
pub fn split(s: &str, pat: &str) -> Vec<String> {
    let pat = if pat.is_empty() { "%s+" } else { pat };
    let mut out = Vec::new();
    let mut st = 0;
    for caps in gmatch(s, &format!("()({pat})")) {
        let (Cap::Pos(p), Cap::Str(sep)) = (&caps[0], &caps[1]) else { unreachable!() };
        let seps = p - 1;
        if seps < st {
            continue;
        }
        out.push(s[st..seps].to_string());
        st = seps + sep.len();
    }
    out.push(s[st..].to_string());
    out
}

/// `string.trim`: remove leading and trailing whitespace.
pub fn trim(s: &str) -> String {
    match1(s, "^%s*(.-)%s*$").unwrap_or_default()
}

/// `string.caseIndependent`: a pattern that matches `s` in any case.
pub fn case_independent(s: &str) -> String {
    let mut a = String::new();
    for c in s.chars() {
        if c.is_ascii_alphabetic() {
            a.push('[');
            a.push(c.to_ascii_uppercase());
            a.push(c.to_ascii_lowercase());
            a.push(']');
        } else if "-.+[]()$^%?*".contains(c) {
            a.push('%');
            a.push(c);
        } else {
            a.push(c);
        }
    }
    a
}

/// `string.multiEscaped`: backslash-escape shell special characters.
pub fn multi_escaped(s: &str) -> String {
    gsub(s, "[? \\\t{}|<>!;#^$&*\"'`()~%[%]]", "\\%0")
}

/// `string.doubleQuoteString`: Lua `("%q"):format(s)`.
pub fn double_quote_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\\n"),
            '\r' => o.push_str("\\r"),
            '\0' => o.push_str("\\000"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// `string.atSymbolEscaped`: `@` -> `\@`.
pub fn at_symbol_escaped(s: &str) -> String {
    s.replace('@', "\\@")
}

/// `string.fillWords(indent, width)`: word wrap with an indent.
pub fn fill_words(s: &str, indent: &str, width: usize) -> String {
    let mut a: Vec<String> = vec![indent.to_string()];
    let mut len = indent.len();
    for word in split(s, "[ \n]+") {
        let wlen = word.len();
        if wlen + len >= width {
            let last = a.len() - 1;
            a[last] = trim(&a[last]);
            a.push("\n".into());
            a.push(indent.into());
            len = indent.len();
        }
        a.push(word);
        a.push(" ".into());
        len += wlen + 1;
    }
    let last = a.len() - 1;
    a[last] = trim(&a[last]);
    a.concat()
}

/// tools/replaceStr.lua: replace `%{key}` with `tostring(varT[key])`
/// (`nil` when the key is missing); `%%{key}` is kept as is.
pub fn replace_str(s: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    gsub_fn(s, "(.?)%%{%s*(.-)%s*}", None, |_, caps| {
        let prev = caps[0].as_str();
        if prev == "%" {
            return None;
        }
        let key = caps[1].as_str();
        Some(prev + &lookup(&key).unwrap_or_else(|| "nil".into()))
    })
    .0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_like_lua() {
        assert_eq!(split("a:b::c", ":"), ["a", "b", "", "c"]);
        assert_eq!(split("", ":"), [""]);
        assert_eq!(split("/a/b", "/"), ["", "a", "b"]);
        assert_eq!(split("a b  c", ""), ["a", "b", "c"]);
        assert_eq!(split("a:", ":"), ["a", ""]);
    }

    #[test]
    fn misc() {
        assert_eq!(trim("  a b \n"), "a b");
        assert_eq!(trim("   "), "");
        assert_eq!(escape("a.b-c"), "a%.b%-c");
        assert_eq!(case_independent("Ab."), "[Aa][Bb]%.");
        assert_eq!(multi_escaped("a b$"), "a\\ b\\$");
        assert_eq!(double_quote_string("a\"b\nc"), "\"a\\\"b\\\nc\"");
        assert_eq!(fill_words("one two three four", "  ", 12), "  one two\n  three\n  four");
        let r = replace_str("Hi %{name}, %{ x } 100%%{y}", |k| match k {
            "name" => Some("Bob".into()),
            _ => None,
        });
        assert_eq!(r, "Hi Bob, nil 100%%{y}");
    }
}
