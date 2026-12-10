//! Port of tools/Dbg.lua: debug tracing to stderr (`module -D`).
//! All tracing calls are no-ops until `activate_debug` is called.

use crate::lval::LVal;
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use std::cell::RefCell;
use std::io::Write;

#[derive(PartialEq)]
enum Mode {
    Quiet,
    /// level 0: only start/fini.
    StartFini,
    Active,
}

struct State {
    mode: Mode,
    warning_on: bool,
    warning_called: bool,
    indent_level: usize,
    vpl: f64,
    current_level: f64,
    level_a: Vec<f64>,
    is_active: bool,
    prefix: String,
}

thread_local! {
    static S: RefCell<State> = RefCell::new(State {
        mode: Mode::Quiet,
        warning_on: true,
        warning_called: false,
        indent_level: 0,
        vpl: 1.0,
        current_level: f64::INFINITY,
        level_a: Vec::new(),
        is_active: false,
        prefix: String::new(),
    });
}

fn err(s: &str) {
    let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(s));
}

fn indent_string(s: &State) -> String {
    " ".repeat(s.indent_level * 2)
}

pub fn set_prefix(prefix: &str) {
    S.with(|s| s.borrow_mut().prefix = format!("{prefix} "));
}

/// `dbg:activateDebug(level, indentLevel)`.
pub fn activate_debug(level: i64, indent_level: Option<usize>) {
    S.with(|s| {
        let mut s = s.borrow_mut();
        if level == 0 {
            s.mode = Mode::StartFini;
        } else if level > 0 {
            s.mode = Mode::Active;
            s.is_active = true;
            s.current_level = level as f64;
            s.level_a.push(level as f64);
            if let Some(i) = indent_level {
                s.indent_level = i;
            }
        } else {
            s.mode = Mode::Quiet;
            s.warning_on = true;
        }
    });
}

pub fn indent_level() -> usize {
    S.with(|s| s.borrow().indent_level)
}

/// `dbg.active()`.
pub fn active() -> bool {
    S.with(|s| s.borrow().is_active)
}

pub fn current_level(level: Option<f64>) {
    S.with(|s| s.borrow_mut().current_level = level.unwrap_or(1.0));
}

pub fn deactivate_warning() {
    S.with(|s| s.borrow_mut().warning_on = false);
}

pub fn activate_warning() {
    S.with(|s| s.borrow_mut().warning_on = true);
}

/// `dbg.indent()`: the current indent when active, else "".
pub fn indent() -> String {
    S.with(|s| {
        let s = s.borrow();
        if s.mode == Mode::Active {
            indent_string(&s)
        } else {
            String::new()
        }
    })
}

/// `dbg.start{...}`.
pub fn start(parts: &[&str]) {
    start_level(None, parts)
}

/// `dbg.start{..., level = n}`.
pub fn start_level(level: Option<f64>, parts: &[&str]) {
    S.with(|s| {
        let mut s = s.borrow_mut();
        if s.mode == Mode::Quiet {
            return;
        }
        let vpl = level.unwrap_or(s.vpl);
        s.level_a.push(vpl);
        s.vpl = vpl;
        if vpl > s.current_level {
            return;
        }
        err(&indent_string(&s));
        err(&parts.concat());
        err("{\n");
        s.indent_level += 1;
    });
}

/// `dbg.fini(s)`.
pub fn fini(name: &str) {
    S.with(|s| {
        let mut s = s.borrow_mut();
        if s.mode == Mode::Quiet {
            return;
        }
        if s.vpl <= s.current_level {
            s.indent_level = s.indent_level.saturating_sub(1);
            let ind = indent_string(&s);
            if name.is_empty() {
                err(&format!("{ind}}}\n"));
            } else {
                err(&format!("{ind}}} {name}\n"));
            }
        }
        if s.level_a.len() > 1 {
            s.level_a.pop();
        }
        s.vpl = s.level_a.last().copied().unwrap_or(f64::NAN);
    });
}

/// `dbg.print{...}`.
pub fn print(parts: &[&str]) {
    print_level(None, parts)
}

/// `dbg.print{..., level = n}`.
pub fn print_level(level: Option<f64>, parts: &[&str]) {
    let go = S.with(|s| {
        let s = s.borrow();
        s.mode == Mode::Active && level.unwrap_or(s.vpl) <= s.current_level
    });
    if !go {
        return;
    }
    let ind = S.with(|s| indent_string(&s.borrow()));
    err(&ind);
    for (i, v) in parts.iter().enumerate() {
        let v = if v.is_empty() { "''" } else { v };
        match v.find('\n') {
            Some(idx) if idx + 1 != v.len() => {
                err(&v[..=idx]);
                let mut rest: Vec<&str> = vec![&v[idx + 1..]];
                rest.extend_from_slice(&parts[i + 1..]);
                // Lua prints the rest of this one string as a new line; the
                // remaining parts follow on the same call.
                print_level(level, &rest[..1]);
                for p in &parts[i + 1..] {
                    err(if p.is_empty() { "''" } else { p });
                }
                return;
            }
            _ => err(v),
        }
    }
}

/// l_rPrint: dump a table as "[k] [k] type value" lines.
pub fn print_tbl(v: &LVal) {
    if !active() {
        return;
    }
    let ind = S.with(|s| indent_string(&s.borrow()));
    rprint(v, 100, &ind);
}

fn rprint(v: &LVal, l: i64, i: &str) -> i64 {
    if l < 1 {
        err("ERROR: Item limit reached.\n");
        return l - 1;
    }
    let LVal::Tbl(t) = v else {
        let ts = match v {
            LVal::Bool(_) => "boolean",
            LVal::Str(_) => "string",
            _ => "number",
        };
        err(&format!("{i} {ts} {}\n", v.to_lua_string()));
        return l - 1;
    };
    err(&format!("{i} table\n"));
    let mut l = l;
    for (k, v) in t {
        let ks = match k {
            crate::lval::LKey::Bool(b) => b.to_string(),
            crate::lval::LKey::Int(n) => n.to_string(),
            crate::lval::LKey::Str(s) => s.clone(),
        };
        l = rprint(v, l, &format!("{i}\t[{ks}]"));
        if l < 0 {
            break;
        }
    }
    l
}

/// `dbg.textA{name=, a=}`.
pub fn text_a(name: &str, a: &[String]) {
    if !active() {
        return;
    }
    let ind = S.with(|s| indent_string(&s.borrow()));
    if a.is_empty() {
        err(&format!("{ind}{name}: (empty)\n"));
        return;
    }
    err(&format!("{ind}{name}:\n"));
    let ind2 = format!("{ind}  ");
    for x in a {
        err(&format!("{ind2}{x}"));
    }
}

/// `dbg.printA{name=, a=}` for a flat array.
pub fn print_a(name: &str, a: &[String]) {
    if !active() {
        return;
    }
    let ind = S.with(|s| indent_string(&s.borrow()));
    let mut o = format!("{ind}{name}");
    for x in a {
        o.push_str(&format!(" \"{x}\""));
    }
    o.push('\n');
    err(&o);
}

/// `dbg.print2D{name=, a=}`.
pub fn print_2d(name: &str, aa: &[Vec<String>]) {
    if !active() {
        return;
    }
    let ind = S.with(|s| indent_string(&s.borrow()));
    for (j, a) in aa.iter().enumerate() {
        let mut o = format!("{ind}{name}[{}]:", j + 1);
        for x in a {
            o.push(' ');
            o.push_str(x);
        }
        o.push('\n');
        err(&o);
    }
}

/// `dbg.printT(name, value)`.
pub fn print_t(name: &str, value: &LVal) {
    if !active() {
        return;
    }
    let ind = S.with(|s| indent_string(&s.borrow()));
    err(&serialize_tbl(&Opts { indent: Some(ind), name: Some(name.into()), keep_double_underscore: true, ..Default::default() }, value));
}

/// `dbg.warning(...)`.
pub fn warning(parts: &[&str]) {
    let (on, prefix) = S.with(|s| {
        let s = s.borrow();
        (s.warning_on, s.prefix.clone())
    });
    if !on {
        return;
    }
    err(&format!("\n{prefix}Warning: {}", parts.concat()));
    S.with(|s| s.borrow_mut().warning_called = true);
}

/// `dbg.error(...)`: print and exit.
pub fn error(parts: &[&str]) -> ! {
    let prefix = S.with(|s| s.borrow().prefix.clone());
    err(&format!("\n{prefix}Error: {}\n", parts.concat()));
    error_exit()
}

pub fn error_exit() -> ! {
    print!("false\n");
    crate::utils::os_exit(1)
}

pub fn warning_called() -> bool {
    S.with(|s| s.borrow().warning_called)
}

pub fn flush() {
    let _ = std::io::stderr().flush();
}
