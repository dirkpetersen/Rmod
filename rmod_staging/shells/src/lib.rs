//! Port of shells/BaseShell.lua and all backends in shells/.
//! The Lua writes to stdout/stderr; here each call returns an `Out` instead.
use std::collections::BTreeMap;

/// One value of varT as `Var:expandT()` hands it to `BaseShell:expand`.
/// `None` means unset (Lua `false`). Keys of complete and export entries
/// keep the Lua form `complete<name>` / `export_shell_function<name>`.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Var(Option<String>),
    /// `priority` / `ref_count` are the priorityStrT / refCountT pairs.
    Path {
        value: Option<String>,
        priority: Vec<(String, Option<String>)>,
        ref_count: Vec<(String, Option<String>)>,
    },
    Alias(Option<String>),
    /// (bash body, csh body)
    ShellFunction(Option<(String, String)>),
    Complete(Option<String>),
    ExportShellFunction(bool),
}

/// varT: sorted by key, as `pairsByKeys` does (byte order, C locale).
pub type VarT = BTreeMap<String, Entry>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    pub stdout: String,
    pub stderr: String,
}

pub trait Shell {
    /// Shell name as given to `BaseShell:build` (sh, bash, zsh, tcsh, ...).
    fn name(&self) -> &'static str;
    /// `myType` (bash -> "sh"); used by `myShellType()`.
    fn shell_type(&self) -> &'static str;
    fn real_shell(&self) -> bool;
    fn set_active(&mut self, active: bool);
    fn is_active(&self) -> bool;
    /// `env` is getenv (HOME, old `_ModuleTableNNN_` blocks); `quarantine` is QuarantineT.
    fn expand(&self, vars: &VarT, env: &dyn Fn(&str) -> Option<String>, quarantine: &dyn Fn(&str) -> bool) -> Out;
    /// `redirect` is `LMOD_REDIRECT ~= "no"`.
    fn echo(&self, args: &[&str], redirect: bool) -> Out;
    fn report_failure(&self) -> String;
}

#[derive(Clone, Copy, PartialEq)]
enum Kind { Bash, Csh, Fish, Nushell, Lisp, Perl, Python, Json, CMake, Bare, R, Rc, Ruby }
use Kind::*;

struct Sh { kind: Kind, name: &'static str, active: bool }

fn lookup(name: &str) -> Option<(&'static str, Kind)> {
    Some(match name {
        "sh" => ("sh", Bash), "bash" => ("bash", Bash),
        "ksh" | "ksh93" | "pdksh" | "mksh" => ("ksh", Bash), "zsh" => ("zsh", Bash),
        "fish" => ("fish", Fish), "nushell" => ("nushell", Nushell),
        "emacs" | "lisp" => ("lisp", Lisp), "csh" => ("csh", Csh), "tcsh" => ("tcsh", Csh),
        "perl" => ("perl", Perl), "python" => ("python", Python), "json" => ("json", Json),
        "cmake" => ("cmake", CMake), "bare" => ("bare", Bare), "r" | "R" => ("r", R),
        "rc" => ("rc", Rc), "ruby" => ("ruby", Ruby),
        _ => return None,
    })
}

/// `BaseShell.isValid`: exact (case sensitive) name.
pub fn is_valid(name: &str) -> bool { lookup(name).is_some() }

/// `BaseShell:build`: lowercased name, unknown names give the bare shell.
pub fn shell_for(name: &str) -> Box<dyn Shell> {
    let (name, kind) = lookup(&name.to_lowercase()).unwrap_or(("bare", Bare));
    Box::new(Sh { kind, name, active: true })
}

/// `dynamic_shell` from src/utils.lua: returns (shell name, arg was a shell).
pub fn dynamic_shell(arg: &str) -> (String, bool) {
    if arg != "shell" && is_valid(arg) { return (arg.to_string(), true); }
    let success = arg == "shell";
    let bare = |n: &str| n.rsplit('/').next().unwrap_or("").to_string();
    let ppid = std::os::unix::process::parent_id();
    if let Ok(p) = std::fs::read_link(format!("/proc/{ppid}/exe")) {
        let n = bare(&p.to_string_lossy());
        if is_valid(&n) { return (n, success); }
    }
    let out = std::process::Command::new("ps").args(["-p", &ppid.to_string(), "-ocomm="]).output();
    let s = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let n = bare(s.strip_prefix('-').unwrap_or(&s).trim_end_matches(is_space));
    (if is_valid(&n) { n } else { "bash".into() }, success)
}

// ---- string helpers from tools/string_utils.lua, utils.lua, fileOps.lua ----

/// Lua `%s` in the C locale.
fn is_space(c: char) -> bool { matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r') }

/// `string.multiEscaped`
pub fn multi_escaped(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    for c in s.chars() {
        if "? \\\t{}|<>!;#^$&*\"'`()~[]".contains(c) { r.push('\\'); }
        r.push(c);
    }
    r
}

/// `string.doubleQuoteString`: Lua 5.1 `%q`.
pub fn double_quote(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' | '\n' => { r.push('\\'); r.push(c) }
            '\r' => r.push_str("\\r"),
            '\0' => r.push_str("\\000"),
            _ => r.push(c),
        }
    }
    r.push('"');
    r
}

/// `gsub(";%s*$","")`
fn strip_semi(s: &str) -> &str {
    let t = s.trim_end_matches(is_space);
    t.strip_suffix(';').unwrap_or(s)
}

/// `unwrap_kind`: name inside `kind<...>`.
fn unwrap_kind<'a>(kind: &str, name: &'a str) -> &'a str {
    let pre = format!("{kind}<");
    let mut from = 0;
    while let Some(i) = name[from..].find(&pre) {
        let st = from + i + pre.len();
        if let Some(j) = name[st..].find(['<', '>']) {
            if name.as_bytes()[st + j] == b'>' { return &name[st..st + j]; }
        }
        from += i + 1;
    }
    name // shortcut: Lua errors here; keys from Hub always match.
}

/// tools/base64.lua encode64 (URL-safe alphabet, `=` padding).
fn encode64(data: &[u8]) -> String {
    const C: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut r = String::new();
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        r.push(C[(b[0] >> 2) as usize] as char);
        r.push(C[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        r.push(if ch.len() > 1 { C[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char } else { '=' });
        r.push(if ch.len() > 2 { C[(b[2] & 63) as usize] as char } else { '=' });
    }
    r
}

/// fileOps.lua `path_regularize(value)` (full = nil).
fn path_regularize(value: &str, home: &str) -> String {
    if value.is_empty() { return String::new(); }
    let b = value.as_bytes();
    let double = b.len() >= 3 && b.ends_with(b"//") && b[b.len() - 3] != b'/';
    let mut v = String::new();
    for c in value.chars() {
        if !(c == '/' && v.ends_with('/')) { v.push(c); }
    }
    let mut v = v.replace("/./", "/");
    if v.ends_with('/') { v.pop(); }
    if let Some(rest) = v.strip_prefix('~') { v = format!("{home}{rest}"); }
    let aa: Vec<&str> = v.split('/').collect();
    let mut a: Vec<&str> = Vec::new();
    let mut icnt = 1; // 0-based index of the next element of aa
    if aa[0] == "." {
        while icnt < aa.len() && aa[icnt] == "." { icnt += 1; }
        a.push(if icnt >= aa.len() { "." } else { aa[icnt] });
        icnt += 1;
    } else {
        a.push(aa[0]);
    }
    a.extend(aa.iter().skip(icnt).filter(|d| **d != "."));
    let mut r = a.join("/");
    if double { r.push_str("//"); }
    r
}

/// utils.lua `path2pathA(path)` with ":" delim.
fn path2path_a(path: &str, home: &str) -> Vec<String> {
    if path.is_empty() { return vec![String::new()]; }
    let mut p = String::new();
    let mut run = 0;
    for c in path.chars() {
        if c == ':' { run += 1; if run <= 2 { p.push(c) } } else { run = 0; p.push(c) }
    }
    let mut a: Vec<String> = p.split(':').map(|s| path_regularize(s, home)).collect();
    // keep only one trailing empty entry
    let keep = a.iter().rposition(|s| !s.is_empty() && s != " ").map_or(1, |i| i + 2);
    a.truncate(keep);
    a
}

/// Nushell `l_quoteValue`: first raw-string delimiter pair not found in value.
fn nu_quote(v: &str) -> String {
    for n in 1..=6 {
        let h = "#".repeat(n);
        let (l, r) = (format!("r{h}'"), format!("'{h}"));
        if !v.contains(&l) && !v.contains(&r) { return format!("{l}{v}{r}"); }
    }
    format!("r#'{v}'#")
}

/// Bash `gsub("\n%s*\n","\n")`: a newline, whitespace, then the last newline of that run.
fn collapse_blank_lines(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut r = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\n' {
            let mut j = i + 1;
            let mut last = None;
            while j < c.len() && is_space(c[j]) { if c[j] == '\n' { last = Some(j) } j += 1; }
            if let Some(m) = last { r.push('\n'); i = m + 1; continue; }
        }
        r.push(c[i]);
        i += 1;
    }
    r
}

fn json_str(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => r.push_str("\\\""), '\\' => r.push_str("\\\\"), '/' => r.push_str("\\/"),
            '\x08' => r.push_str("\\b"), '\x0c' => r.push_str("\\f"), '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"), '\t' => r.push_str("\\t"), _ => r.push(c),
        }
    }
    r.push('"');
    r
}

/// tools/json.lua encodes an empty table as `[]`.
fn json_obj(m: &BTreeMap<String, String>) -> String {
    if m.is_empty() { return "[]".into(); }
    let a: Vec<String> = m.iter().map(|(k, v)| format!("{}:{}", json_str(k), v)).collect();
    format!("{{{}}}", a.join(","))
}

/// JsonShell state. Keys are emitted sorted; tools/json.lua uses Lua hash order.
#[derive(Default)]
struct JsonT { alias: BTreeMap<String, String>, func: BTreeMap<String, String>, env: BTreeMap<String, String>, unset: Vec<String> }

// ---- the backends ----

impl Sh {
    fn expand_var(&self, o: &mut String, j: &mut JsonT, k: &str, v: &str, is_path: bool, home: &str) {
        let dotted = k.contains('.');
        let s = match self.kind {
            Bash if !dotted => format!("{k}={};\nexport {k};\n", multi_escaped(v).replace('\n', "\"\n\"")),
            Csh if !dotted => format!("setenv {k} {};\n", multi_escaped(&v.replace('!', "\\!"))),
            Fish => {
                let mut v = multi_escaped(v);
                if is_path && !k.starts_with("__LMOD_REF_COUNT_") { v = v.replace(':', " "); }
                format!("set -x -g {k} {v};\n")
            }
            Nushell if is_path && !k.starts_with("__LMOD_REF_COUNT_") && k != "MODULEPATH" => {
                let pa = path2path_a(v, home);
                let qa: Vec<String> = if k.starts_with("__LMOD_STACK_") { pa } else { pa.iter().map(|p| nu_quote(p)).collect() };
                format!("$env.{k} = [{},];\n", qa.join(", "))
            }
            Nushell => format!("$env.{k} = {};\n", nu_quote(v)),
            R => format!("Sys.setenv(\"{k}\"={});\n", double_quote(v)),
            Python => format!("os.environ[{}] = {};\n", double_quote(k), double_quote(v)),
            Perl => format!("$ENV{{{k}}}={};\n", double_quote(v).replace('@', "\\@")),
            CMake => format!("set(ENV{{{k}}} {})\n", double_quote(v)),
            Lisp if !dotted => format!("(setenv \"{k}\" \"{}\")\n", multi_escaped(v)),
            Ruby => format!("ENV[{}] = {}\n", double_quote(k), double_quote(v)),
            Rc if !dotted => format!("{k}='{}';\n", v.replace('\'', "''")),
            Json => { j.env.insert(k.into(), json_str(v)); String::new() }
            _ => String::new(),
        };
        o.push_str(&s);
    }

    fn unset(&self, o: &mut String, j: &mut JsonT, k: &str) {
        let dotted = k.contains('.');
        let s = match self.kind {
            Bash if !dotted => format!("unset {k};\n"),
            Csh if !dotted => format!("unsetenv {k};\n"),
            Fish => format!("set -e {k};\n"),
            Nushell => format!("$env.{k} = $nothing\n"),
            R => format!("Sys.unsetenv(\"{k}\")\n"),
            Python => { let q = double_quote(k); format!("os.environ[{q}] = ''\ndel os.environ[{q}]\n") }
            Perl => format!("delete $ENV{{{k}}};\n"),
            CMake => format!("unset(ENV{{{k}}})\n"),
            Lisp if !dotted => format!("(setenv \"{k}\" nil)\n"),
            Ruby => format!("ENV[{}] = nil\n", double_quote(k)),
            Rc if !dotted => format!("{k}=()\n"),
            Json => { j.unset.push(k.into()); String::new() }
            _ => String::new(),
        };
        o.push_str(&s);
    }

    fn set_alias(&self, o: &mut String, j: &mut JsonT, k: &str, v: Option<&str>) {
        let s = match (self.kind, v) {
            (Bash, None) => format!("unalias {k} 2> /dev/null || true;\n"),
            (Bash, Some(v)) => format!("alias {k}={};\n", multi_escaped(strip_semi(v))),
            (Csh, None) => format!("unalias {k};\n"),
            (Csh, Some(v)) => {
                let mut v = v.replace("$*", "\\!*");
                for d in '0'..='9' { v = v.replace(&format!("${d}"), &format!("\\!:{d}")); }
                let mut cs = v.chars().rev();
                if let (Some(c), Some(';')) = (cs.next(), cs.next()) {
                    if is_space(c) { v.truncate(v.len() - 2); }
                }
                format!("alias {k} '{v}';\n")
            }
            (Fish, None) => format!("functions -e {k};\n"),
            (Fish, Some(v)) => format!("alias {k}='{}';\n", strip_semi(v)),
            // shortcut: Lua crashes on an unset alias for rc; here it is an empty body.
            (Rc, v) => format!("fn {k} {{ {} $* }}\n", v.unwrap_or("")),
            (Json, v) => { j.alias.insert(k.into(), v.map_or("false".into(), json_str)); String::new() }
            _ => String::new(),
        };
        o.push_str(&s);
    }

    fn set_shell_function(&self, o: &mut String, j: &mut JsonT, k: &str, v: Option<(&str, &str)>) {
        match (self.kind, v) {
            (Bash, None) => o.push_str(&format!("unset -f {k} 2> /dev/null || true;\n")),
            (Bash, Some((b, _))) => {
                let f = collapse_blank_lines(strip_semi(b));
                o.push_str(&format!("{k} () {{ {}; \n}};\n", f.strip_suffix('\n').unwrap_or(&f)));
            }
            (Csh, v) => self.set_alias(o, j, k, Some(v.map_or("", |p| p.1))),
            (Json, v) => {
                let s = v.map_or("false".into(), |(b, c)| format!("[{},{}]", json_str(b), json_str(c)));
                j.func.insert(k.into(), s);
            }
            _ => {}
        }
    }

    fn set_complete(&self, o: &mut String, k: &str, v: Option<&str>) {
        let n = unwrap_kind("complete", k);
        let s = match (self.kind, v) {
            (Bash, Some(v)) => format!("[[ -n \"${{BASH_VERSION:-}}\" ]] && complete {v} {n};\n"),
            (Bash, None) => format!("[[ -n \"${{BASH_VERSION:-}}\" ]] && complete -r {n};\n"),
            (Csh, Some(v)) => format!("complete {n} {};\n", multi_escaped(v)),
            (Csh, None) => format!("uncomplete {n};\n"),
            _ => String::new(),
        };
        o.push_str(&s);
    }

    fn set_export_shell_function(&self, o: &mut String, k: &str, v: bool) {
        if self.kind == Bash {
            let n = unwrap_kind("export_shell_function", k);
            let cmd = if v { "export -f" } else { "unset -f" };
            o.push_str(&format!("[[ -n \"${{BASH_VERSION:-}}\" ]] && {cmd} {n} 2> /dev/null || true;\n"));
        }
    }

    fn set_var(&self, o: &mut String, j: &mut JsonT, k: &str, v: Option<&str>, is_path: bool,
               env: &dyn Fn(&str) -> Option<String>, quarantine: &dyn Fn(&str) -> bool, home: &str) {
        match v {
            None => self.unset(o, j, k),
            Some(v) if k == "_ModuleTable_" => self.expand_mt(o, j, v, env, home),
            Some(v) => if !quarantine(k) { self.expand_var(o, j, k, v, is_path, home) },
        }
    }

    /// `BaseShell:expandMT`: split the base64 module table into 512-byte blocks.
    fn expand_mt(&self, o: &mut String, j: &mut JsonT, vstr: &str, env: &dyn Fn(&str) -> Option<String>, home: &str) {
        let vv = encode64(vstr.as_bytes());
        let mut t = BTreeMap::new();
        let n = if vv.is_empty() { 0 } else { (vv.len() - 1) / 512 + 1 };
        for i in 0..n {
            t.insert(format!("_ModuleTable{:03}_", i + 1), &vv[i * 512..vv.len().min((i + 1) * 512)]);
        }
        let sz = n.to_string();
        t.insert("_ModuleTable_Sz_".into(), &sz);
        for (k, v) in &t { self.expand_var(o, j, k, v, false, home); }
        // Lua counts the Sz entry as a block too, so the first stale block survives.
        for i in t.len() + 1.. {
            let name = format!("_ModuleTable{i:03}_");
            if env(&name).is_none() { break; }
            self.unset(o, j, &name);
        }
    }

    fn report_success(&self, o: &mut String, j: &JsonT) {
        let s = match self.kind {
            R => "mlstatus <- TRUE\n".into(),
            Python => "_mlstatus = True\n".into(),
            Perl => "$_mlstatus = 1;\n".into(),
            CMake => "set (_mlstatus TRUE)\n".into(),
            Ruby => "_mlstatus = true\n".into(),
            Json => {
                let u: Vec<String> = j.unset.iter().map(|s| json_str(s)).collect();
                let u = if u.is_empty() { "[]".into() } else { format!("[{}]", u.join(",")) };
                format!("{{\"_mlstatus\":true,\"alias\":{},\"env\":{},\"shellFunc\":{},\"unset\":{}}}",
                        json_obj(&j.alias), json_obj(&j.env), json_obj(&j.func), u)
            }
            _ => String::new(),
        };
        o.push_str(&s);
    }

    fn bare_expand(vars: &VarT) -> Out {
        let s = |v: &Option<String>| v.clone().unwrap_or_else(|| "false".into());
        let a: Vec<String> = vars.iter().map(|(k, e)| {
            let v = match e {
                Entry::Var(v) | Entry::Alias(v) | Entry::Complete(v) | Entry::Path { value: v, .. } => s(v),
                // shortcut: Lua prints the table address here ("table: 0x..."); nobody parses it.
                Entry::ShellFunction(v) => if v.is_some() { "table".into() } else { "false".into() },
                Entry::ExportShellFunction(b) => b.to_string(),
            };
            format!("{k}: {}", multi_escaped(&v))
        }).collect();
        Out { stdout: String::new(), stderr: a.join("\n") + "\n" }
    }
}

impl Shell for Sh {
    fn name(&self) -> &'static str { self.name }
    fn shell_type(&self) -> &'static str {
        match self.kind {
            Bash => "sh", Csh => "csh", Fish => "fish", Nushell => "nushell", Lisp => "lisp",
            Perl => "perl", Python => "python", Json => "json", CMake => "cmake", Bare => "bare",
            R => "r", Rc => "rc", Ruby => "ruby",
        }
    }
    fn real_shell(&self) -> bool { matches!(self.kind, Bash | Csh | Fish | Nushell | Rc) }
    fn set_active(&mut self, active: bool) { self.active = active }
    fn is_active(&self) -> bool { self.active }

    fn expand(&self, vars: &VarT, env: &dyn Fn(&str) -> Option<String>, quarantine: &dyn Fn(&str) -> bool) -> Out {
        if self.kind == Bare { return Sh::bare_expand(vars); }
        let mut o = String::new();
        if !self.active { return Out::default(); }
        let home = env("HOME").unwrap_or_else(|| "~".into());
        let mut j = JsonT::default();
        if !vars.is_empty() && self.kind == Python { o.push_str("import os\n"); }
        for (k, e) in vars {
            match e {
                Entry::Var(v) => self.set_var(&mut o, &mut j, k, v.as_deref(), false, env, quarantine, &home),
                Entry::Path { value, priority, ref_count } => {
                    for (pk, pv) in priority.iter().chain(ref_count) {
                        match pv {
                            Some(pv) => self.expand_var(&mut o, &mut j, pk, pv, true, &home),
                            None => self.unset(&mut o, &mut j, pk),
                        }
                    }
                    self.set_var(&mut o, &mut j, k, value.as_deref(), true, env, quarantine, &home);
                }
                Entry::Alias(v) => self.set_alias(&mut o, &mut j, k, v.as_deref()),
                Entry::ShellFunction(v) => self.set_shell_function(&mut o, &mut j, k, v.as_ref().map(|(b, c)| (b.as_str(), c.as_str()))),
                Entry::Complete(_) | Entry::ExportShellFunction(_) => {}
            }
        }
        // s_delayT: completions and exported functions come last, in key order.
        for (k, e) in vars {
            match e {
                Entry::Complete(v) => self.set_complete(&mut o, k, v.as_deref()),
                Entry::ExportShellFunction(v) => self.set_export_shell_function(&mut o, k, *v),
                _ => {}
            }
        }
        self.report_success(&mut o, &j);
        Out { stdout: o, stderr: String::new() }
    }

    fn echo(&self, args: &[&str], redirect: bool) -> Out {
        let quote: fn(&str) -> String = match self.kind {
            Bash | Fish | Nushell | Lisp | Bare => |l| l.replace('\'', "'\"'\"'").replace(' ', "' '"),
            Rc => |l| l.replace('\'', "''"),
            _ => return Out { stdout: String::new(), stderr: args.concat() }, // _echo / pager
        };
        if !redirect { return Out { stdout: String::new(), stderr: args.concat() }; }
        let mut o = String::new();
        for a in args {
            for line in a.strip_suffix('\n').unwrap_or(a).split('\n') {
                o.push_str(&format!("echo '{}';\n", quote(line)));
            }
        }
        Out { stdout: o, stderr: String::new() }
    }

    fn report_failure(&self) -> String {
        match self.kind {
            R => "mlstatus <- FALSE\n", Python => "_mlstatus = False\n", Perl => "$_mlstatus = 0;\n",
            CMake => "set (_mlstatus FALSE)\n", Json => "{\"_mlstatus\":false}", Lisp => "t\n",
            Ruby => "_mlstatus = false\n", _ => "\nfalse\n",
        }.into()
    }
}
