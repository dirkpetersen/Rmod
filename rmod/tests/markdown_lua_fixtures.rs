//! Compare with outputs of the Lua code, made by fixtures/markdown/gen_fixtures.lua.
use rmod::markdown_detector::try_is_markdown as is_markdown;
use rmod::markdown_processor::{supports_color, to_terminal_color as to_terminal};

#[test]
fn matches_lua_output() {
    let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/markdown/fixtures.bin")).unwrap();
    let f: Vec<&str> = data.split(|&c| c == 0).map(|s| std::str::from_utf8(s).unwrap()).collect();
    let mut n = 0;
    for r in f.chunks_exact(4) {
        let detect = match is_markdown(r[0]) {
            Ok(b) => b.to_string(),
            Err(e) => format!("ERR:{e}"),
        };
        // Lua adds "file:line: " to the error message; the Rust message has no position.
        let want = match r[1].split_once(": ") {
            Some((pos, msg)) if r[1].starts_with("ERR:") => format!("ERR:{msg}").replace(&format!("{pos}: "), ""),
            _ => r[1].to_string(),
        };
        assert_eq!(detect, want, "isMarkdown {:?}", r[0]);
        assert_eq!(to_terminal(r[0], false), r[2], "toTerminal no color {:?}", r[0]);
        assert_eq!(to_terminal(r[0], true), r[3], "toTerminal color {:?}", r[0]);
        n += 1;
    }
    assert!(n > 4000, "only {n} fixtures");
}

#[test]
fn color_choice() {
    assert!(supports_color(None, Some("xterm-256color")));
    assert!(supports_color(Some("yes"), Some("dumb")));
    assert!(!supports_color(Some("no"), Some("xterm")));
    assert!(!supports_color(None, None));
    assert!(supports_color(Some("maybe"), Some("screen")));
}
