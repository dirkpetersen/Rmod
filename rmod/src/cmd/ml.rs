//! Port of src/ml_cmd.in.lua.

use crate::lval::LVal;
use crate::tools::i18n::{i18n, msg_args};
use std::io::Write;

fn msg(key: &str, kv: &[(&str, &str)]) -> String {
    let a: Vec<(&str, LVal)> = kv.iter().map(|(k, v)| (*k, LVal::from(*v))).collect();
    i18n(key, &msg_args(&a)).unwrap_or_default()
}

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

pub fn main(args: Vec<String>) -> i32 {
    // shortcut: initialize_lmod() (SitePackage hooks, lmod_config.lua) is not run.
    crate::my_globals::init_cosmic();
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
            eprint!("{}\n\n-----------------------------------------------\n  Robert McLay, TACC\n     mclay@tacc.utexas.edu\n", msg("ml_help", &[]));
            return 0;
        } else if v == "-" {
            eprint!("{}", msg("ml_opt", &[("v", &v)]));
            return 1;
        } else if let Some(n) = ml_opt_args(&v) {
            if cmd.is_some() {
                eprint!("{}", msg("ml_misplaced_opt", &[("opt", &v)]));
                return 1;
            }
            grab = n;
            let t = if matches!(v.as_str(), "--versoin" | "--ver" | "--v" | "-v") { "--version".into() } else { v };
            opt_a.push(t);
        } else if v == "--" {
            stop = true;
        } else if v.starts_with("--") {
            eprint!("{}", msg("ml_opt", &[("v", &v)]));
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
