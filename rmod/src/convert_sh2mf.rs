//! Port of src/convertSh2MF.lua (with the MF_Base/MF_Lua/MF_TCL writers it uses).
//!
//! Source a shell script, diff the environment, aliases, shell functions and
//! completions before and after, and return the modulefile commands.

use crate::pager::find_in_path;
use crate::tools::capture::capture;
use crate::tools::file_ops::path_regularize;
use crate::tools::string_utils::double_quote_string;
use crate::utils::path2path_a;
use std::collections::BTreeMap;

const SEP: &str = "%__________blk_divider__________%";
// shortcut: the Lua code runs "lua printEnvT.lua" to dump the env as a Lua table;
// "env -0" gives the same data without a Lua interpreter (needs GNU or BSD env).
const PRINT_ENV: &str = "env -0";

const IGNORE: &[&str] = &[
    "BASH_ENV", "COLUMNS", "DISPLAY", "EDITOR", "ENV", "ENV2", "GROUP", "HISTFILE", "HISTSIZE",
    "HOME", "HOST", "HOSTTYPE", "LC_ALL", "LINES", "LMOD_CMD", "LMOD_DIR",
    "LMOD_FULL_SETTARG_SUPPORT", "LMOD_PKG", "LMOD_ROOT", "LMOD_SETTARG_CMD",
    "LMOD_SETTARG_FULL_SUPPORT", "LMOD_VERSION", "LOGNAME", "MACHTYPE", "MAILER", "MODULESHOME",
    "OLDPWD", "OSTYPE", "PAGER", "PRINTER", "PS1", "PS2", "PWD", "REMOTEHOST", "REPLYTO",
    "SHELL", "SHLVL", "SSH_ASKPASS", "SSH_CLIENT", "SSH_CONNECTION", "SSH_TTY", "TERM", "TTY",
    "TZ", "USER", "VENDOR", "VISUAL", "_", "module",
];

/// (args, flgErr, source, redirect, complete, alias, funcs) per shell.
fn shell_template(name: &str) -> [&'static str; 7] {
    match name {
        "tcsh" => ["-e -f -c", "", "source", ">& /dev/stdout", "complete", "alias", ""],
        "ksh" => ["-c", "set -e;", ".", "2>&1", "", "alias",
                  r"typeset +f | while read f; do typeset -f ${f%\(\)}; echo; done"],
        "zsh" => ["-f -c", "setopt errexit;", ".", "2>&1", "", "alias", "declare -f"],
        "sh" => ["-c", "set -e;", ".", "2>&1", "", "alias", ""],
        _ => ["--noprofile -norc -c", "set -e;", ".", "2>&1", "complete", "alias", "declare -f"],
    }
}

// ---------------------------------------------------------------- helpers

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}
fn trim_start(s: &str) -> &str {
    s.trim_start_matches(|c: char| c.is_ascii() && is_space(c as u8))
}
fn trim(s: &str) -> &str {
    trim_start(s).trim_end_matches(|c: char| c.is_ascii() && is_space(c as u8))
}

/// The value as Lua reads it back after serializeTbl wrote it: values with
/// brackets, newlines or double quotes go into a long string, which drops a
/// leading newline and maps \r, \r\n and \n\r to \n.
fn lua_roundtrip(v: &str) -> String {
    if !v.contains(['[', ']', '\n', '"']) {
        return v.to_string();
    }
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' || c == b'\r' {
            if i + 1 < b.len() && (b[i + 1] == b'\n' || b[i + 1] == b'\r') && b[i + 1] != c {
                i += 1;
            }
            out.push(b'\n');
        } else {
            out.push(c);
        }
        i += 1;
    }
    let s = crate::tools::bytes::decode(&out);
    s.strip_prefix('\n').map(str::to_string).unwrap_or(s)
}

/// convertSh2MF.lua l_cleanPath: keep the PATH dirs that hold gcc, lua,
/// python, csh or bash (all dirs when PATH starts with /usr/).
fn clean_path(value: &str) -> String {
    let mut path_a: Vec<String> = Vec::new();
    for p in value.split(':').map(|p| path_regularize(p, false)) {
        if !path_a.contains(&p) {
            path_a.push(p);
        }
    }
    let my_path = path_a.join(":");
    let mut keep = vec![value.starts_with("/usr/"); path_a.len()];
    for exe in ["gcc", "lua", "python", "csh", "bash"] {
        if let (cmd, true) = find_in_path(exe, &my_path) {
            let dir = cmd.rfind('/').map_or("./", |i| &cmd[..=i]).trim_end_matches('/');
            let d = path_regularize(dir, false);
            if let Some(i) = path_a.iter().position(|x| *x == d) {
                keep[i] = true;
            }
        }
    }
    path_a.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(":")
}

/// l_cleanEnv: keep only HOME, USER, LD_LIBRARY_PATH, LUA_CPATH, LUA_PATH and a
/// cleaned PATH in the process env.
fn l_clean_env() {
    for (k, v) in std::env::vars_os() {
        let k = crate::tools::bytes::decode_os(&k);
        match k.as_str() {
            "HOME" | "USER" | "LD_LIBRARY_PATH" | "LUA_CPATH" | "LUA_PATH" => {}
            "PATH" => crate::tools::bytes::set_var("PATH", clean_path(&crate::tools::bytes::decode_os(&v))),
            _ => std::env::remove_var(&k),
        }
    }
}

// ---------------------------------------------------------------- parsers

fn is_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'?' | b'\'')
}
fn run_len(b: &[u8], p: usize, f: fn(u8) -> bool) -> usize {
    b[p..].iter().take_while(|c| f(**c)).count()
}

/// MF_Base l_extractAliases.
fn extract_aliases(shell: &str, mut s: &str) -> BTreeMap<String, String> {
    let mut t = BTreeMap::new();
    let tcsh = shell == "tcsh";
    let prefix = if shell == "bash" { "alias " } else { "" };
    let sfx = if tcsh { "\t" } else { "='" };
    loop {
        let b = s.as_bytes();
        let mut hit = None;
        for p in 0..b.len() {
            if !s[p..].starts_with(prefix) {
                continue;
            }
            let ns = p + prefix.len();
            let n = run_len(b, ns, is_name);
            if n > 0 && s[ns + n..].starts_with(sfx) {
                let mut ie = ns + n + sfx.len();
                if tcsh && b.get(ie) == Some(&b'(') {
                    ie += 1;
                }
                hit = Some((s[ns..ns + n].to_string(), ie));
                break;
            }
        }
        let Some((name, ie)) = hit else { break };
        let (js, je) = if tcsh {
            let Some(n) = s[ie..].find('\n').map(|x| x + ie) else { break };
            (if n > ie && b[n - 1] == b')' { n - 1 } else { n }, n + 1)
        } else {
            let Some(js) = s[ie..].find("'\n").map(|x| x + ie) else { break };
            (js, js + 2)
        };
        t.insert(name, s[ie..js].to_string());
        s = &s[je..];
    }
    t
}

/// MF_Base l_extractFuncs: name ?()<space>{ body\n}\n
fn extract_funcs(mut s: &str) -> BTreeMap<String, String> {
    let mut t = BTreeMap::new();
    loop {
        let b = s.as_bytes();
        let mut hit = None;
        for p in 0..b.len() {
            let n = run_len(b, p, |c| is_name(c) || c == b'-');
            if n == 0 {
                continue;
            }
            let mut i = p + n;
            if b.get(i) == Some(&b' ') {
                i += 1;
            }
            if !s[i..].starts_with("()") {
                continue;
            }
            i += 2;
            let w = run_len(b, i, is_space);
            if w > 0 && b.get(i + w) == Some(&b'{') {
                hit = Some((s[p..p + n].to_string(), i + w + 1));
                break;
            }
        }
        let Some((name, start)) = hit else { break };
        let Some(js) = s[start..].find("\n}\n").map(|x| x + start) else { break };
        t.insert(name, s[start..=js].to_string());
        s = &s[js + 3..];
    }
    t
}

/// MF_Base l_extractComplete (bash and tcsh only).
fn extract_complete(shell: &str, s: &str) -> BTreeMap<String, String> {
    let mut t = BTreeMap::new();
    let Some(last) = s.rfind('\n') else { return t };
    for line in s[..last].split('\n') {
        if shell == "tcsh" {
            let n = run_len(line.as_bytes(), 0, is_name);
            if n == 0 || line.as_bytes().get(n) != Some(&b' ') {
                continue;
            }
            let name = line[..n].to_string();
            let rest = trim(&line[n + 1..]);
            let body = rest.find('\'').and_then(|a| rest[a + 1..].find('\'').map(|z| &rest[a + 1..a + 1 + z]));
            match body {
                Some(body) => t.insert(name, body.to_string()),
                None => t.remove(&name),
            };
        } else {
            let mut l = line;
            if let Some(r) = l.strip_prefix("complete ") {
                l = r.trim_start_matches(' ');
            }
            let lb = l.as_bytes();
            let mut st = lb.len();
            while st > 0 && is_name(lb[st - 1]) {
                st -= 1;
            }
            if st == lb.len() {
                continue;
            }
            t.insert(l[st..].to_string(), trim(&l[..st]).to_string());
        }
    }
    t
}

fn is_bash_func(k: &str) -> bool {
    k.strip_prefix("BASH_FUNC_").is_some_and(|r| r.contains('%'))
}

/// Parse an "env -0" block. Keep only the BASH_FUNC_*% entries when `export`.
fn parse_env(block: &str, export: bool) -> BTreeMap<String, String> {
    block
        .split('\0')
        .filter_map(|e| e.split_once('='))
        .filter(|(k, _)| is_bash_func(k) == export)
        .map(|(k, v)| (k.to_string(), lua_roundtrip(v)))
        .collect()
}

// ---------------------------------------------------------------- output factory

struct Mf {
    tcl: bool,
}

impl Mf {
    fn cmd(&self, lua: &str, tcl: &str, k: &str, v: &str) -> String {
        if self.tcl {
            format!("{tcl} {k} {{{v}}}")
        } else {
            format!("{lua}({},{})", double_quote_string(k), double_quote_string(v))
        }
    }
    fn setenv(&self, k: &str, v: &str) -> String {
        self.cmd("setenv", "setenv", k, v)
    }
    fn prepend_path(&self, k: &str, v: &str) -> String {
        self.cmd("prepend_path", "prepend-path", k, v)
    }
    fn append_path(&self, k: &str, v: &str) -> String {
        self.cmd("append_path", "append-path", k, v)
    }
    fn alias(&self, k: &str, v: &str) -> String {
        self.cmd("set_alias", "set-alias", k, v)
    }
    fn shell_function(&self, k: &str, v: &str) -> String {
        if self.tcl {
            format!("set-function {k} {{{v}}}")
        } else {
            format!("set_shell_function({},{},\"\")", double_quote_string(k), double_quote_string(v))
        }
    }
    fn complete(&self, shell: &str, k: &str, v: &str) -> String {
        if self.tcl {
            format!("complete {shell} {k} {{{v}}}")
        } else {
            format!("complete({},{},{})", double_quote_string(shell), double_quote_string(k), double_quote_string(v))
        }
    }
    fn export_shell_function(&self, k: &str) -> String {
        if self.tcl { String::new() } else { format!("export_shell_function({})", double_quote_string(k)) }
    }

    /// MF_Base:processVars
    fn process_vars(&self, old: &BTreeMap<String, String>, new: &BTreeMap<String, String>, a: &mut Vec<String>) {
        if self.tcl {
            a.push("#%Module".into());
        }
        for (k, v) in new {
            if IGNORE.contains(&k.as_str()) || k.starts_with("_ModuleTable") {
                continue;
            }
            let Some(old_v) = old.get(k) else {
                a.push(self.setenv(k, v));
                continue;
            };
            let old_a = path2path_a(Some(old_v), ":", false);
            let new_a = path2path_a(Some(v), ":", false);
            let Some(idx) = new_a.iter().position(|p| old_a.contains(p)) else {
                a.push(self.setenv(k, v));
                continue;
            };
            let (mut pre, mut app) = (Vec::new(), Vec::new());
            for (i, p) in new_a.iter().enumerate() {
                if !old_a.contains(p) {
                    if i <= idx { pre.push(p) } else { app.push(p) }
                }
            }
            a.extend(pre.iter().rev().map(|p| self.prepend_path(k, p)));
            a.extend(app.iter().map(|p| self.append_path(k, p)));
        }
    }
}

/// Emit `f(k, v)` for each entry of `new` that is missing from `old` or differs.
fn diff(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>, a: &mut Vec<String>, f: impl Fn(&str, &str) -> String) {
    for (k, v) in new {
        if old.get(k) != Some(v) {
            a.push(f(k, v));
        }
    }
}

// ---------------------------------------------------------------- convertSh2MF

/// `convertSh2MF(shellName, style, cleanEnv, script)` -> (success, msg,
/// modulefile lines). style is "lua"/"lmod"/"tcl" (case-insensitive).
pub fn convert_sh2mf(shell_name: &str, style: &str, clean_env: bool, script: &str) -> (bool, String, Vec<String>) {
    match l_convert_sh2mf(shell_name, style, clean_env, script) {
        Ok(a) => (true, String::new(), a),
        Err(msg) => (false, msg, Vec::new()),
    }
}

/// l_convertSh2MF; Err holds the message for the user.
fn l_convert_sh2mf(shell_name: &str, style: &str, make_clean_env: bool, script: &str) -> Result<Vec<String>, String> {
    let shell = match shell_name {
        "tcsh" | "csh" => "tcsh",
        "sh" | "dash" => "sh",
        "zsh" => "zsh",
        "ksh" => "ksh",
        _ => "bash",
    };
    let [args, flg_err, source, redirect, complete, alias, funcs] = shell_template(shell);

    if make_clean_env {
        l_clean_env();
    }
    let path = crate::tools::bytes::var("PATH").unwrap_or_default();
    let shell_path = find_in_path(shell, &path).0;
    let script_q = script.replace('"', "\\\\\"");
    let p = PRINT_ENV;
    let cmd = format!(
        "{shell_path} {args} \" {flg_err} {p}; echo {SEP}; {alias}; echo {SEP}; {funcs}; echo {SEP}; \
         {complete}; echo {SEP}; {p}; echo {SEP}; {source} {script_q} {redirect}; echo {SEP}; \
         {p}; echo {SEP}; {alias}; echo {SEP}; {funcs}; echo {SEP}; {complete}; echo {SEP}; \
         {p}; echo {SEP}; \""
    );
    let (out, status) = capture(&cmd, None);

    let mut blk: Vec<&str> = Vec::new();
    let mut rest = out.as_str();
    for _ in 0..11 {
        match rest.find(SEP) {
            None => {
                blk.push(rest);
                break;
            }
            Some(i) => {
                blk.push(trim_start(&rest[..i]));
                rest = &rest[i + SEP.len()..];
            }
        }
    }

    if !status {
        let err = blk.get(5).copied().unwrap_or("nil");
        return Err(format!(
            "Error found in sourcing script \"{script}\": {err}\nIf this is a bash script please try:\n  $ set -exv; . {script}\n\
             See https://lmod.readthedocs.io/en/latest/260_sh_to_modulefile.html for details.\n"
        ));
    }
    if blk.len() < 9 {
        return Err("convertSh2MF script failed to produce 7 blocks\n".into());
    }
    let b = |i: usize| blk.get(i).copied().unwrap_or("");

    let mf = Mf { tcl: style.eq_ignore_ascii_case("tcl") };
    let mut a = Vec::new();
    mf.process_vars(&parse_env(b(0), false), &parse_env(b(6), false), &mut a);
    // shortcut: Lua errors out for "sh" (no alias pattern); here sh gets no aliases.
    if shell != "sh" {
        diff(&extract_aliases(shell, b(1)), &extract_aliases(shell, b(7)), &mut a, |k, v| mf.alias(k, v));
    }
    if matches!(shell, "bash" | "zsh" | "ksh") {
        diff(&extract_funcs(b(2)), &extract_funcs(b(8)), &mut a, |k, v| mf.shell_function(k, v));
    }
    if matches!(shell, "bash" | "tcsh") {
        diff(&extract_complete(shell, b(3)), &extract_complete(shell, b(9)), &mut a, |k, v| mf.complete(shell, k, v));
    }
    let old_x = parse_env(b(4), true);
    for k in parse_env(b(10), true).keys() {
        if !old_x.contains_key(k) {
            let r = &k["BASH_FUNC_".len()..];
            if let Some(i) = r.find('%').filter(|i| *i > 0) {
                a.push(mf.export_shell_function(&r[..i]));
            }
        }
    }
    Ok(a)
}
