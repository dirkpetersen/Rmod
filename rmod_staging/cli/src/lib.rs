//! Port of tools/Optiks.lua, tools/Optiks_Option.lua, src/Options.lua and
//! src/parseVersion.lua (the `module` command line options).
#![allow(non_snake_case)]

mod btbl;
mod version;
pub use btbl::beautiful_tbl;
pub use version::parse_version;

use std::collections::{HashMap, VecDeque};

/// A Lua value, for lookup of a MasterTbl field by its Lua name.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Val {
    #[default]
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<String>),
}

trait LuaVal: Sized {
    fn to_val(&self) -> Val;
    fn from_val(v: Val) -> Self;
}
impl LuaVal for bool {
    fn to_val(&self) -> Val { Val::Bool(*self) }
    fn from_val(v: Val) -> Self { v == Val::Bool(true) }
}
impl LuaVal for i64 {
    fn to_val(&self) -> Val { Val::Num(*self as f64) }
    fn from_val(v: Val) -> Self { if let Val::Num(n) = v { n as i64 } else { 0 } }
}
impl LuaVal for Option<String> {
    fn to_val(&self) -> Val { self.clone().map_or(Val::Nil, Val::Str) }
    fn from_val(v: Val) -> Self { if let Val::Str(s) = v { Some(s) } else { None } }
}
impl LuaVal for Val {
    fn to_val(&self) -> Val { self.clone() }
    fn from_val(v: Val) -> Self { v }
}

macro_rules! master_tbl {
    ($($f:ident: $t:ty),* $(,)?) => {
        /// Parsed `module` options; field names are the Lua dest names.
        #[derive(Clone, Debug, Default)]
        pub struct MasterTbl {
            $(pub $f: $t,)*
            pub pargs: Vec<String>,
            pub cmdHelpMsg: String,
            pub pod: String,
        }
        impl MasterTbl {
            /// Lua names of all fields.
            pub const NAMES: &'static [&'static str] =
                &[$(stringify!($f),)* "pargs", "cmdHelpMsg", "pod"];
            /// Look a field up by its Lua name (as `masterTbl().<name>`).
            pub fn get(&self, name: &str) -> Val {
                match name {
                    $(stringify!($f) => self.$f.to_val(),)*
                    "pargs" => Val::List(self.pargs.clone()),
                    "cmdHelpMsg" => Val::Str(self.cmdHelpMsg.clone()),
                    "pod" => Val::Str(self.pod.clone()),
                    _ => Val::Nil,
                }
            }
            fn set(&mut self, name: &str, v: Val) {
                match name {
                    $(stringify!($f) => self.$f = LuaVal::from_val(v),)*
                    _ => unreachable!("unknown dest {name}"),
                }
            }
        }
    };
}

master_tbl! {
    cmdHelp: bool, availStyle: Option<String>, rt: bool, brief: bool, debug: i64,
    dbglvl: Option<String>, pinVersions: bool, defaultOnly: bool, quiet: bool,
    expert: bool, terse: bool, initial: bool, latest: bool, ignoreCache: bool,
    novice: bool, rawDisplay: bool, twidth: Option<String>, version: bool,
    regexp: bool, gitversion: bool, dumpversion: bool, dumpname: bool,
    checkSyntax: bool, config: bool, miniConfig: bool, configjson: bool,
    reportMT: bool, reportTimer: bool, force: bool, redirect: bool,
    redirect_off: bool, show_hidden: bool, timeout: Val, trace: bool,
    no_extensions: bool, protected_vars: bool, location: bool,
    terseShowExtensions: bool, cmdPod: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    StoreTrue,
    Store,
    Count,
}
use Act::*;

pub const PROG_NAME: &str = "module";
pub const USAGE: &str = "module [options] sub-command [args ...]";
pub const DESCRIPTION: &str = "This tool allow a user to control their environment by load and unloading modulefiles.  See https://lmod.readthedocs.org for more details.";

/// (names, dest, action, help) in Options.lua order. Help of availStyle is built at run time.
const OPTS: &[(&[&str], &str, Act, &str)] = &[
    (&["-h", "-?", "-H", "--help"], "cmdHelp", StoreTrue, "This help message"),
    (&["-s", "--style"], "availStyle", Store, ""),
    (&["--regression_testing"], "rt", StoreTrue, "Lmod regression testing"),
    (&["-b", "--brief"], "brief", StoreTrue, "brief listing with only user specified modules"),
    (&["-D"], "debug", Count, "Program tracing written to stderr"),
    (&["--debug"], "dbglvl", Store, "Program tracing written to stderr (where dbglvl is a number 1,2,3)"),
    (&["--pin_versions"], "pinVersions", StoreTrue, "When doing a restore use specified version, do not follow defaults"),
    (&["-d", "--default"], "defaultOnly", StoreTrue, "List default modules only when used with avail"),
    (&["-q", "--quiet"], "quiet", StoreTrue, "Do not print out warnings"),
    (&["--expert"], "expert", StoreTrue, "Expert mode"),
    (&["-t", "--terse"], "terse", StoreTrue, "Write out in machine readable format for commands: list, avail, spider, savelist"),
    (&["--initial_load"], "initial", StoreTrue, "loading Lmod for first time in a user shell"),
    (&["--latest"], "latest", StoreTrue, "Load latest (ignore default)"),
    (&["-I", "--ignore_cache"], "ignoreCache", StoreTrue, "Treat the cache file(s) as out-of-date"),
    (&["--novice"], "novice", StoreTrue, "Turn off expert and quiet flag"),
    (&["--raw"], "rawDisplay", StoreTrue, "Print modulefile in raw output when used with show"),
    (&["-w", "--width"], "twidth", Store, "Use this as max term width"),
    (&["-v", "--version"], "version", StoreTrue, "Print version info and quit"),
    (&["-r", "--regexp"], "regexp", StoreTrue, "use regular expression match"),
    (&["--gitversion"], "gitversion", StoreTrue, "Dump git version in a machine readable way and quit"),
    (&["--dumpversion"], "dumpversion", StoreTrue, "Dump version in a machine readable way and quit"),
    (&["--dumpname"], "dumpname", StoreTrue, "Dump the name Lmod in a machine readable way and quit"),
    (&["--check_syntax", "--checkSyntax"], "checkSyntax", StoreTrue, "Checking module command syntax: do not load"),
    (&["--config"], "config", StoreTrue, "Report Lmod Configuration"),
    (&["--miniConfig"], "miniConfig", StoreTrue, "Report Lmod Configuration differences"),
    (&["--config_json"], "configjson", StoreTrue, "Report Lmod Configuration in json format"),
    (&["--mt"], "reportMT", StoreTrue, "Report Module Table State"),
    (&["--timer"], "reportTimer", StoreTrue, "report run times"),
    (&["-f", "--force"], "force", StoreTrue, "force removal of a sticky module or save an empty collection"),
    (&["--redirect"], "redirect", StoreTrue, "Send the output of list, avail, spider to stdout (not stderr)"),
    (&["--no_redirect"], "redirect_off", StoreTrue, "Force output of list, avail and spider to stderr"),
    (&["--show_hidden", "-A", "--all"], "show_hidden", StoreTrue, "Avail and spider will report hidden modules"),
    (&["--spider_timeout"], "timeout", Store, "a timeout for spider"),
    (&["-T", "--trace"], "trace", StoreTrue, "trace major changes such as loads"),
    (&["--nx", "--no_extensions"], "no_extensions", StoreTrue, "Do not print extensions"),
    (&["--protected_vars"], "protected_vars", StoreTrue, "(Interal Use Only) When Lmod is protecting LD_PRELOAD and LD_LIBRARY_PATH"),
    (&["--loc", "--location"], "location", StoreTrue, "Just print the file location when using show "),
    (&["--terse_show_extensions"], "terseShowExtensions", StoreTrue, "report extensions when doing a terse avail"),
    (&["--pod"], "cmdPod", StoreTrue, "Generate pod format"),
];

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Optiks:parseEnvArg, quirks included (e.g. "-t --width=55" drops "-t").
fn parse_env_arg(opt: &str) -> Vec<String> {
    let s = opt.as_bytes();
    let len = s.len();
    // Lua s:sub(a, b) with 1-based a and b (b < 0 counts from the end).
    let sub = |a: usize, b: isize| {
        let b = if b < 0 { len as isize + b + 1 } else { b } as usize;
        if a > b { String::new() } else { String::from_utf8_lossy(&s[a - 1..b.min(len)]).into_owned() }
    };
    let find = |from: usize, f: &dyn Fn(u8) -> bool| (from..=len).find(|&p| f(s[p - 1]));
    let mut out = Vec::new();
    let mut idx = 1;
    loop {
        if let Some(j) = find(idx, &|b| is_ws(b)) {
            idx = (j..=len).take_while(|&p| is_ws(s[p - 1])).last().unwrap() + 1;
        }
        if idx > len {
            return out;
        }
        let c = s[idx - 1];
        if c == b'"' || c == b'\'' {
            let j = find(idx + 1, &|b| b == c).unwrap_or(0);
            out.push(sub(idx + 1, j as isize - 1));
            // Lua loops forever here when no space follows the quote; stop instead.
            if j == 0 || find(idx, &|b| is_ws(b)).is_none() {
                return out;
            }
            continue;
        }
        let i = find(idx, &|b| is_ws(b)).unwrap_or(0);
        out.push(sub(idx, i as isize - 1));
        if i == 0 {
            return out;
        }
        idx = i;
    }
}

/// Option name of a key: Lua `key:find("^(%-%-?)([^=-][^=]*)")`.
fn opt_name(key: &str) -> Option<&str> {
    let ok = |r: &str| r.chars().next().map_or(false, |c| c != '=' && c != '-');
    let rest = if key.starts_with("--") && ok(&key[2..]) {
        &key[2..]
    } else if key.starts_with('-') && ok(&key[1..]) {
        &key[1..]
    } else {
        return None;
    };
    Some(rest.split('=').next().unwrap())
}

fn style_info(style: &str) -> (Vec<String>, String) {
    let mut dflt = "system".to_string();
    let mut a = Vec::new();
    for (i, s) in style.split(':').enumerate() {
        let mut s = s.to_string();
        if s.len() >= 2 && s.starts_with('<') && s.ends_with('>') {
            s = s[1..s.len() - 1].to_string();
            dflt = s.clone();
        } else if i == 0 {
            dflt = s.clone();
        }
        a.push(s);
    }
    (a, dflt)
}

fn display(names: &[&str], dest: &str, act: Act) -> String {
    let a: Vec<String> = names
        .iter()
        .map(|v| match act {
            Store if v.len() < 3 => format!("{v} {dest}"),
            Store => format!("{v}={dest}"),
            _ => v.to_string(),
        })
        .collect();
    a.join(" ")
}

fn rows(style: &str) -> Vec<(String, String)> {
    let (styles, dflt) = style_info(style);
    OPTS.iter()
        .map(|(names, dest, act, help)| {
            let h = if *dest == "availStyle" {
                format!("Site controlled avail style: {} (default: {})", styles.join(" "), dflt)
            } else {
                help.to_string()
            };
            (display(names, dest, *act), h)
        })
        .collect()
}

/// Optiks:buildHelpMsg for the `module` options (`term_width` = TermWidth()).
pub fn build_help_msg(avail_style: &str, term_width: isize) -> String {
    let a: Vec<Vec<String>> = rows(avail_style).into_iter().map(|(d, h)| vec![format!("  {d}"), h]).collect();
    let tbl = beautiful_tbl(&a, term_width - 1, true, str::len).unwrap_or_default();
    format!("Usage: {USAGE}\n\nOptions:\n{tbl}\n")
}

/// Optiks:buildManPod for the `module` options.
pub fn build_man_pod(avail_style: &str) -> String {
    let items: Vec<String> = rows(avail_style).into_iter().map(|(d, h)| format!("=item I<{d}>\n\n{h}")).collect();
    let b = [
        "=encoding UTF-8", &format!("{PROG_NAME} "), "=head1 SYNOPSIS", USAGE, "=head1 DESCRIPTION",
        DESCRIPTION, "=head1 OPTIONS", "=over 4", &items.join("\n\n"), "=back",
    ];
    b.join("\n\n")
}

/// Options:singleton: parse `args` (after the shell name) with LMOD_OPTIONS
/// (`env_arg`) in front. `avail_style` is LMOD_AVAIL_STYLE, `term_width` is
/// TermWidth(), `usage` gives Usage() for --pod. Returns the table and the
/// LmodWarning messages (Lmod warns and continues on bad options).
pub fn parse(
    args: &[String],
    env_arg: Option<&str>,
    avail_style: &str,
    term_width: isize,
    usage: &dyn Fn() -> String,
) -> (MasterTbl, Vec<String>) {
    let mut keys: HashMap<String, usize> = HashMap::new();
    for (i, (names, ..)) in OPTS.iter().enumerate() {
        for n in names.iter() {
            for v in [n.to_string(), n.replace('_', "-")] {
                keys.insert(opt_name(&v).unwrap().to_string(), i);
            }
        }
    }
    let mut t = MasterTbl { availStyle: Some(style_info(avail_style).1), timeout: Val::Num(0.0), ..Default::default() };
    let mut warn = Vec::new();
    let mut argA: VecDeque<String> = env_arg.map(parse_env_arg).unwrap_or_default().into();
    argA.extend(args.iter().cloned());
    let mut no_process = false;

    while let Some(mut key) = argA.pop_front() {
        // split grouped single letter options: "-tdw=60" -> "-t -d -w=60"
        let c: Vec<char> = key.chars().collect();
        if !no_process && c.len() > 1 && c[0] == '-' && c[1].is_ascii_alphanumeric() {
            let mut a = Vec::new();
            for j in 1..c.len() {
                if c.get(j + 1) != Some(&'=') {
                    a.push(format!("-{}", c[j]));
                } else {
                    a.push(format!("-{}", c[j..].iter().collect::<String>()));
                    break;
                }
            }
            key = a.remove(0);
            for p in a.into_iter().rev() {
                argA.push_front(p);
            }
        }
        let name = opt_name(&key);
        if key == "--" {
            no_process = true;
        } else if name.is_none() || no_process {
            t.pargs.push(key);
            no_process = true;
        } else {
            let name = name.unwrap();
            let eq_arg = key.find('=').map(|p| key[p + 1..].to_string());
            let Some(&i) = keys.get(name) else {
                warn.push(format!("Unknown Option: \"{name}\"\n"));
                continue;
            };
            let (_, dest, act, _) = OPTS[i];
            let v = match act {
                StoreTrue => Val::Bool(true),
                Count => Val::Num(t.get(dest).to_val_num() + 1.0),
                Store => match eq_arg.or_else(|| argA.pop_front()) {
                    Some(s) => Val::Str(s),
                    None => {
                        warn.push(format!("No value given for option: \"{name}\"\n"));
                        Val::Nil
                    }
                },
            };
            t.set(dest, v);
        }
    }

    if t.cmdHelp || t.pargs.first().map(String::as_str) == Some("help") {
        t.cmdHelpMsg = build_help_msg(avail_style, term_width);
    }
    if t.cmdPod {
        let a = [
            build_man_pod(avail_style), "\n".into(), "=head1 COMMAND OVERVIEW\n".into(), usage(), "\n".into(),
            "=head1 AUTHOR\n\n".into(), "Robert McLay mclay@tacc.utexas.edu".into(),
        ];
        t.pod = a.join("\n");
    }
    (t, warn)
}

impl Val {
    fn to_val_num(&self) -> f64 {
        if let Val::Num(n) = self { *n } else { 0.0 }
    }
}
