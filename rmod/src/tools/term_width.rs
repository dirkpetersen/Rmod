//! Port of tools/TermWidth.lua, tools/haveTermSupport.lua.

use crate::tools::column_table::is_space;
use crate::tools::cosmic;
use std::cell::Cell;
use std::io::{IsTerminal, Read};
use std::process::{Command, Stdio};
use std::time::Duration;

thread_local! {
    /// `s_width`: TermWidth() caches its first answer.
    static S_WIDTH: Cell<Option<i64>> = const { Cell::new(None) };
}

/// `TermWidth()`: LMOD_TERM_WIDTH, else COLUMNS, else the tty size (at least 30).
pub fn term_width() -> usize {
    let w = S_WIDTH.with(|c| {
        if c.get().is_none() {
            c.set(Some(term_width_env()));
        }
        c.get().unwrap()
    });
    w.max(0) as usize
}

/// `haveTermSupport()`: Lua needs the lua-term module; Rust always has isatty.
pub fn have_term_support() -> bool {
    true
}

/// `connected2Term()`: TERM set and stderr is a tty.
pub fn connected2_term() -> bool {
    std::env::var_os("TERM").is_some() && std::io::stderr().is_terminal()
}

/// TermWidth() from the process env, probing stty/tput with l_withCaptureEnv
/// (LMOD_LD_LIBRARY_PATH / LMOD_LD_PRELOAD as LD_LIBRARY_PATH / LD_PRELOAD).
pub fn term_width_env() -> i64 {
    let mut env = Vec::new();
    for (k, v) in [("LMOD_LD_LIBRARY_PATH", "LD_LIBRARY_PATH"), ("LMOD_LD_PRELOAD", "LD_PRELOAD")] {
        if let Some(val) = cosmic::with(|c| c.get(k, Some(""))).filter(|s| !s.is_empty()) {
            env.push((v.to_string(), val));
        }
    }
    let get = |k| crate::tools::bytes::var(k).ok();
    term_width_from(get("LMOD_TERM_WIDTH").as_deref(), get("COLUMNS").as_deref(), |w| {
        ask_system(w, std::env::var_os("TERM").is_some(), &env)
    })
}

/// Lua `tonumber` for the integer values used here (surrounding blanks allowed).
/// shortcut: fractional and hex values are rejected (Lua accepts them); upgrade if a site uses them.
fn lua_tonumber(s: Option<&str>) -> Option<i64> {
    s?.trim_matches(is_space).parse().ok()
}

/// TermWidth(): LMOD_TERM_WIDTH wins unclamped; else COLUMNS; else `ask(80)` (the stty/tput probe).
/// The last two are raised to at least 30. The Lua code caches the result; callers may too.
pub fn term_width_from(lmod_term_width: Option<&str>, columns: Option<&str>, ask: impl FnOnce(i64) -> i64) -> i64 {
    if let Some(w) = lua_tonumber(lmod_term_width) {
        return w;
    }
    let w = lua_tonumber(columns).unwrap_or_else(|| ask(80));
    w.max(30)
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

