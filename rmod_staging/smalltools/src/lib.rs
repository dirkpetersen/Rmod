//! Ports of Lmod's small standalone programs: addto, clearLMOD_cmd, epoch and ml_cmd.
//! Each `<name>_main` takes the arguments without argv[0] and returns the exit code.

use std::collections::HashMap;
use std::io::Write;

// ---------------------------------------------------------------------------
// Minimal Optiks (tools/Optiks.lua) clone: only what these tools use.

enum Act {
    Flag,
    Count,
    Store,
}

struct Opt(&'static [&'static str], &'static str, Act);

/// Lua pattern `^(%-%-?)([^=-][^=]*)`: the option name without dashes and `=value`.
fn opt_name(key: &str) -> Option<&str> {
    for d in [2, 1] {
        if key.len() >= d && key.as_bytes()[..d].iter().all(|&c| c == b'-') {
            let rest = &key[d..];
            if rest.starts_with(|c| c != '=' && c != '-') {
                return Some(rest.split('=').next().unwrap());
            }
        }
    }
    None
}

/// Returns the option values (by dest) and the positional args, or Err(exit code).
fn optiks_parse(
    opts: &[Opt],
    help: &str,
    args: Vec<String>,
) -> Result<(HashMap<&'static str, String>, Vec<String>), i32> {
    let sys = [
        Opt(&["-h", "-?", "--help"], "Optiks_help", Act::Flag),
        Opt(&["--version"], "Optiks_version", Act::Flag),
    ];
    let find = |name: &str| {
        opts.iter()
            .chain(sys.iter())
            .find(|o| o.0.iter().any(|n| opt_name(n) == Some(name) || opt_name(&n.replace('_', "-")) == Some(name)))
    };
    let err = |msg: String| {
        // The Lua original crashes here (ProgName is nil); this is the message it meant to print.
        eprint!("\nError: {msg}\n");
        Err(1)
    };
    let mut q: std::collections::VecDeque<String> = args.into();
    let mut m: HashMap<&'static str, String> = HashMap::new();
    let mut pargs = Vec::new();
    let mut no_process = false;
    while let Some(mut key) = q.pop_front() {
        let b = key.as_bytes().to_vec();
        // Split grouped single letter options: "-tdw=60" -> "-t -d -w=60".
        if !no_process && b.len() >= 2 && b[0] == b'-' && b[1].is_ascii_alphanumeric() {
            let mut a: Vec<Vec<u8>> = Vec::new();
            let mut current = b[1];
            for j in 1..b.len() {
                match b.get(j + 1) {
                    Some(b'=') => {
                        a.push([b"-", &b[j..]].concat());
                        break;
                    }
                    nxt => {
                        a.push(vec![b'-', current]);
                        current = nxt.copied().unwrap_or(0);
                    }
                }
            }
            let mut a = a.into_iter().map(|v| String::from_utf8_lossy(&v).into_owned());
            key = a.next().unwrap();
            for (i, s) in a.enumerate() {
                q.insert(i, s);
            }
        }
        let name = opt_name(&key);
        if key == "--" {
            no_process = true;
        } else if name.is_none() || no_process {
            pargs.push(key);
            no_process = true;
        } else {
            let name = name.unwrap();
            let Some(o) = find(name) else {
                return err(format!("Unknown Option: \"{name}\"\n"));
            };
            let v = match o.2 {
                Act::Flag => "true".to_string(),
                Act::Count => (m.get(o.1).map_or(0, |c| c.parse::<i64>().unwrap()) + 1).to_string(),
                Act::Store => match key.find('=') {
                    Some(i) => key[i + 1..].to_string(),
                    None => match q.pop_front() {
                        Some(v) => v,
                        None => return err(format!("No value given for option: \"{name}\"\n")),
                    },
                },
            };
            m.insert(o.1, v);
        }
    }
    if m.contains_key("Optiks_help") {
        print!("{help}");
        return Err(0);
    }
    if m.contains_key("Optiks_version") {
        println!("1.0");
        return Err(0);
    }
    Ok((m, pargs))
}

fn getenv(name: &str) -> Option<String> {
    if name.is_empty() || name.contains(['=', '\0']) {
        return None;
    }
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------------
// addto (src/addto.in.lua)

/// Optiks help text (BeautifulTbl layout, no wrapping needed for these short rows).
fn optiks_help(usage: &str, rows: &[(&str, &str)]) -> String {
    let w = rows.iter().map(|r| r.0.len()).max().unwrap_or(0) + 2;
    let mut s = format!("Usage: {usage}\n\nOptions:\n");
    let sys = [("-h -? --help", "Show this help message and exit"), ("--version", "Output version info and exit")];
    for (a, b) in rows.iter().chain(sys.iter()) {
        s += &format!("{:<w$}  {b}\n", format!("  {a}"));
    }
    s
}

pub fn addto_main(args: Vec<String>) -> i32 {
    let opts = [
        Opt(&["-v", "--verbose"], "verbosityLevel", Act::Count),
        Opt(&["--append"], "appendFlg", Act::Flag),
        Opt(&["-e", "--exist", "--exists"], "existFlg", Act::Flag),
        Opt(&["-d", "--delete"], "delete", Act::Flag),
        Opt(&["-D", "--debug"], "debug", Act::Flag),
        Opt(&["--clean"], "cleanFlg", Act::Flag),
        Opt(&["--sep", "--delim"], "delim", Act::Store),
    ];
    // shortcut: --debug (Dbg tracing to stderr) is accepted but prints nothing; port Dbg if needed.
    let (m, pargs) = match optiks_parse(&opts, &optiks_help(
        "Usage: addto [options] envVar path1 path2 ...",
        &[("-v --verbose", ""), ("--append", ""), ("-e --exist --exists", ""), ("-d --delete", ""),
          ("-D --debug", ""), ("--clean", "Remove extra '/'s"), ("--sep=delim --delim=delim", "delimiter (default is ':')")],
    ), args) {
        Ok(r) => r,
        Err(rc) => return rc,
    };
    let (append, exist, clean) = (m.contains_key("appendFlg"), m.contains_key("existFlg"), m.contains_key("cleanFlg"));
    let delim = m.get("delim").map_or(":", |s| s.as_str());
    let Some(name) = pargs.first() else {
        eprintln!("lua: addto: bad argument #1 to 'getenv' (string expected, got nil)");
        return 1;
    };

    // None is Lua's `false`: an empty path entry.
    let clean_path = |p: &str| -> Option<String> {
        let mut p = p.to_string();
        if clean {
            p = p.replace("//", "/");
            if p.ends_with('/') {
                p.pop();
            }
        }
        (!p.is_empty()).then_some(p)
    };
    let build = |s: &str, a: &mut Vec<Option<String>>| {
        if s == ":" {
            a.push(None);
        } else {
            a.extend(s.split(':').map(clean_path));
        }
    };
    let mut value_a = Vec::new();
    for p in &pargs[1..] {
        build(p, &mut value_a);
    }
    let mut env_a = Vec::new();
    if let Some(v) = getenv(name) {
        build(&v, &mut env_a);
    }

    let mut env_t: HashMap<Option<String>, i64> = HashMap::new();
    for (j, p) in env_a.iter().enumerate() {
        env_t.entry(p.clone()).or_insert(j as i64 + 1);
    }
    let max_idx = env_a.len() as i64;
    let mut seen = std::collections::HashSet::new();
    for (j, p) in value_a.into_iter().enumerate() {
        if !seen.insert(p.clone()) {
            continue;
        }
        let idx = j as i64 + 1;
        // Faithful to the Lua bug: --exist tests the index number, not the path, as a directory.
        if exist && !std::path::Path::new(&idx.to_string()).is_dir() {
            continue;
        }
        env_t.insert(p, if append { max_idx + idx } else { -idx });
    }
    let mut a: Vec<_> = env_t.into_iter().collect();
    a.sort_by_key(|x| x.1);
    let out: Vec<String> = a.into_iter().map(|x| x.0.unwrap_or_default()).collect();
    println!("{}", out.join(delim));
    0
}

// ---------------------------------------------------------------------------
// clearLMOD_cmd (src/clearLMOD_cmd.in.lua)


pub fn clear_lmod_cmd_main(args: Vec<String>) -> i32 {
    let opts = [
        Opt(&["-q", "--quiet"], "quiet", Act::Flag),
        Opt(&["--simple"], "simple", Act::Flag),
        Opt(&["--full"], "full", Act::Flag),
        Opt(&["-s", "--shell"], "shell", Act::Store),
    ];
    let (m, _) = match optiks_parse(&opts, &optiks_help(
        "Usage: ",
        &[("-q --quiet", ""), ("--simple", ""), ("--full", ""), ("-s shell --shell=shell", "")],
    ), args) {
        Ok(r) => r,
        Err(rc) => return rc,
    };
    let shell = m.get("shell").map_or("bash", |s| s.as_str());
    let mut o = String::new();
    // The original only ever sets values to "", so only the unset branches are reachable.
    let unsetenv = |n: &str| match shell {
        "csh" => format!("unsetenv {n};\n"),
        "python" => format!("os.environ['{n}'] = ''\ndel os.environ['{n}']\n"),
        _ => format!("unset {n};\n"),
    };
    for n in ["_ModuleTable_Sz_", "LOADEDMODULES", "_LMFILES_"] {
        o += &unsetenv(n);
    }
    let keys: Vec<String> = std::env::vars_os().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
    if !m.contains_key("full") {
        for k in 1.. {
            let n = format!("_ModuleTable{k:03}_");
            if getenv(&n).is_none() {
                break;
            }
            o += &unsetenv(&n);
        }
        for k in keys.iter().filter(|k| k.starts_with("__LMOD_REF_COUNT_")) {
            o += &unsetenv(k);
        }
        print!("{o}");
        return 0;
    }
    if !m.contains_key("quiet") {
        eprint!("Executing a module purge and removing all Lmod environment variables, aliases and shell functions\n");
        eprint!("This includes the module and ml commands!\n");
    }
    for n in [
        "SETTARG_TAG1", "SETTARG_TAG2", "MODULESHOME", "MODULEPATH", "MODULEPATH_ROOT",
        "LMOD_MODULERCFILE", "LMOD_MODULERC", "MODULERCFILE", "TARG_TITLE_BAR_PAREN",
        "__Init_Default_Modules",
    ] {
        o += &unsetenv(n);
    }
    for n in ["module", "ml", "clearMT", "clearLmod", "xSetTitleLmod"] {
        match shell {
            "csh" => o += &format!("unalias {n};\n"),
            "python" => {}
            _ => o += &format!("unset -f {n} 2> /dev/null || true;\n"),
        }
    }
    let is_mt = |k: &str| {
        // Lua pattern ^_ModuleTable%d%d+_
        k.strip_prefix("_ModuleTable").is_some_and(|r| {
            let d = r.bytes().take_while(u8::is_ascii_digit).count();
            d >= 2 && r.as_bytes().get(d) == Some(&b'_')
        })
    };
    for k in keys.iter().filter(|k| k.starts_with("LMOD") || is_mt(k)) {
        o += &unsetenv(k);
    }
    print!("{o}");
    0
}

// ---------------------------------------------------------------------------
// epoch (proj_mgmt/epoch.in.lua)

/// Lua `print` of a number: `%.14g`.
fn fmt_g14(x: f64) -> String {
    // shortcut: assumes 1 <= x < 1e14 (true for epoch seconds); add exponent form for other ranges.
    let int_digits = (x.abs().log10().floor() as i32 + 1).max(1);
    let s = format!("{:.*}", (14 - int_digits).max(0) as usize, x);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

pub fn epoch_main(_args: Vec<String>) -> i32 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    println!("{}", fmt_g14(d.as_secs() as f64 + d.subsec_micros() as f64 * 1.0e-6));
    0
}

// ---------------------------------------------------------------------------
// ml (src/ml_cmd.in.lua)

const ML_HELP: &str = r#"   ml: A handy front end for the module command:

   Simple usage:
   -------------
     $ ml
                              means: module list
     $ ml foo bar
                              means: module load foo bar
     $ ml -foo -bar baz goo
                              means: module unload foo bar;
                                     module load baz goo;
     $ ml -- -I
                              means unload I not --ignore_cache
   Command usage:
   --------------

   Any module command can be given after ml:

   if name is a subcommand like avail, save, load, restore, show, swap,...
       $ ml name  arg1 arg2 ...

   All options must go before the subcommand:
       $ ml --terse avail

   Then this is the same :
       $ module name arg1 arg2 ...

   Shorthand:
   ----------
       ml r  -> ml restore
       ml s  -> ml save
       ml sl -> ml savelist
       ml sw -> ml swap

   Loading Modules named "r" or "spider" or other module commands
   --------------------------------------------------------------

   Any modules named "r" or any other module commands must be loaded like this:

      ml load r
      ml load spider
"#;

/// Number of values a module option takes, or None if it is not one.
fn ml_opt_args(v: &str) -> Option<usize> {
    match v {
        "--localvar" | "--spider_timeout" | "--spider-timeout" | "--style" | "-s" | "--width" | "-w" => Some(1),
        "-D" | "-?" | "-h" | "--help" | "-H" | "--brief" | "-b" | "--config" | "--config_json"
        | "--config-json" | "--default" | "-d" | "--dumpversion" | "--dumpname" | "--expert"
        | "--novice" | "--force" | "-f" | "--gitversion" | "--ignore_cache" | "--ignore-cache"
        | "-I" | "--initial_load" | "--initial-load" | "--latest" | "--location" | "--loc"
        | "--miniConfig" | "--mt" | "--old_style" | "--pin_versions" | "--pin-versions" | "--pod"
        | "--quiet" | "-q" | "--raw" | "--redirect" | "--no_redirect" | "--no-redirect"
        | "--regexp" | "-r" | "--show_hidden" | "--show-hidden" | "--all" | "-A" | "--terse"
        | "-t" | "--terse_show_extensions" | "--timer" | "--trace" | "-T" | "--version"
        | "--versoin" | "--ver" | "--v" | "-v" => Some(0),
        _ => None,
    }
}

fn ml_cmd_name(v: &str) -> Option<&'static str> {
    Some(match v {
        "avail" | "av" | "available" => "avail",
        "category" | "cat" => "category",
        "describe" | "mcc" => "describe",
        "disable" => "disable",
        "getdefault" | "gd" => "getdefault",
        "help" => "help",
        "key" | "keyword" => "keyword",
        "last-error" | "last_error" => "last-error",
        "list" => "list",
        "listdefault" | "ld" => "listdefault",
        "load" | "add" => "load",
        "purge" => "purge",
        "r" | "restore" => "restore",
        "refresh" => "refresh",
        "reset" => "reset",
        "overview" | "ov" => "overview",
        "s" | "save" | "setdefault" | "sd" => "save",
        "savelist" | "sl" => "savelist",
        "search" => "search",
        "show" => "show",
        "spider" => "spider",
        "swap" | "sw" | "switch" => "swap",
        "tablelist" => "tablelist",
        "try-load" | "tryload" | "try-add" | "tryadd" => "try-load",
        "is-loaded" | "isloaded" => "is-loaded",
        "is-avail" | "isAvail" => "is-avail",
        "unload" | "rm" | "del" | "delete" => "unload",
        "unuse" => "unuse",
        "update" => "update",
        "use" => "use",
        "whatis" => "whatis",
        _ => return None,
    })
}

pub fn ml_cmd_main(args: Vec<String>) -> i32 {
    // shortcut: initialize_lmod() (SitePackage hooks, lmod_config.lua, LMOD_LANG messages) is
    // not run; messages are English only. Wire in the main crate's init/i18n at merge.
    let (mut arg_a, mut opt_a, mut cmd) = (Vec::new(), Vec::<String>::new(), None);
    let (mut grab, mut verbose, mut old_style, mut show, mut stop) = (0, false, false, false, false);
    for v in args {
        if stop {
            arg_a.push(v);
        } else if grab > 0 {
            opt_a.push(v);
            grab -= 1;
        } else if v == "--Verbose" {
            verbose = true;
        } else if v == "--old_style" {
            old_style = true;
        } else if v == "--show" {
            show = true;
        } else if v == "--help" || v == "-?" || v == "-h" {
            eprint!("{ML_HELP}\n\n-----------------------------------------------\n  Robert McLay, TACC\n     mclay@tacc.utexas.edu\n");
            return 0;
        } else if v == "-" {
            eprint!("Option: \"{v}\" is unknown.\n  Try ml --help for usage.\n");
            return 1;
        } else if let Some(n) = ml_opt_args(&v) {
            if cmd.is_some() {
                eprint!("ml error: misplaced option: \"{v}\"\n  Try ml --help for usage.\n");
                return 1;
            }
            grab = n;
            let t = if matches!(v.as_str(), "--versoin" | "--ver" | "--v" | "-v") { "--version".into() } else { v };
            opt_a.push(t);
        } else if v == "--" {
            stop = true;
        } else if v.starts_with("--") {
            eprint!("Option: \"{v}\" is unknown.\n  Try ml --help for usage.\n");
            return 1;
        } else if let (Some(c), None) = (ml_cmd_name(&v), cmd) {
            cmd = Some(c);
            stop = true;
        } else {
            arg_a.push(v);
        }
    }

    let q = |s: &str| format!("'{s}'");
    let opts = opt_a.join(" ");
    let mut a = vec!["module".to_string(), opts.clone()];
    if let Some(c) = cmd {
        a.push(c.into());
    } else if arg_a.is_empty() {
        a.push("list".into());
    } else if !old_style {
        a.push("load".into());
    }
    if cmd.is_none() && !arg_a.is_empty() && old_style {
        let (u, b): (Vec<&String>, Vec<&String>) = arg_a.iter().partition(|s| s.starts_with('-'));
        let u: Vec<String> = u.iter().map(|s| q(&s[1..])).collect();
        let b: Vec<String> = b.iter().map(|s| q(s)).collect();
        if !u.is_empty() {
            a.push("unload".into());
            a.push(u.join(" "));
            if !b.is_empty() {
                a.push("; module".into());
                a.push(opts);
            }
        }
        if !b.is_empty() {
            a.push("load ".into());
            a.push(b.join(" "));
        }
    } else {
        a.extend(arg_a.iter().map(|s| q(s)));
    }
    let s = a.join(" ");
    if verbose || show {
        eprintln!("{s}");
    }
    if !show {
        println!("{s}");
    }
    let _ = std::io::stdout().flush();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g14() {
        assert_eq!(fmt_g14(1796890385.35), "1796890385.35");
        assert_eq!(fmt_g14(1796890385.0), "1796890385");
        assert_eq!(fmt_g14(1796890385.123456), "1796890385.1235");
    }

    #[test]
    fn optname() {
        assert_eq!(opt_name("--sep=x"), Some("sep"));
        assert_eq!(opt_name("-v"), Some("v"));
        assert_eq!(opt_name("-"), None);
        assert_eq!(opt_name("---x"), None);
        assert_eq!(opt_name("foo"), None);
    }
}
