//! Port of src/addto.in.lua.

use crate::lval::{LKey, LTbl, LVal};
use crate::tools::optiks::{Action, Optiks, OptiksArgs, OptiksOption};
use std::collections::BTreeMap;

/// Optiks result flag (store_true dest).
pub(crate) fn flag(t: &LTbl, dest: &str) -> bool {
    t.get(&LKey::from(dest)).is_some_and(LVal::truthy)
}

/// os.getenv: None for names the C library rejects.
pub(crate) fn getenv(name: &str) -> Option<String> {
    if name.is_empty() || name.contains(['=', '\0']) {
        return None;
    }
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    let mut p = Optiks::new(OptiksArgs {
        usage: Some("Usage: addto [options] envVar path1 path2 ...".into()),
        version: Some("1.0".into()),
        ..Default::default()
    });
    p.add_option(OptiksOption::new(&["-v", "--verbose"], "verbosityLevel", Action::Count, None));
    for (names, dest, help) in [
        (&["--append"][..], "appendFlg", None),
        (&["-e", "--exist", "--exists"][..], "existFlg", None),
        (&["-d", "--delete"][..], "delete", None),
        (&["-D", "--debug"][..], "debug", None),
        (&["--clean"][..], "cleanFlg", Some("Remove extra '/'s")),
    ] {
        p.add_option(OptiksOption::new(names, dest, Action::StoreTrue, help));
    }
    let mut sep = OptiksOption::new(&["--sep", "--delim"], "delim", Action::Store, Some("delimiter (default is ':')"));
    sep.default = Some(":".into());
    p.add_option(sep);
    let (t, pargs) = p.parse(&args);
    // shortcut: --debug (Dbg tracing to stderr) is accepted but prints nothing.
    let (append, exist, clean) = (flag(&t, "appendFlg"), flag(&t, "existFlg"), flag(&t, "cleanFlg"));
    let delim = t.get(&LKey::from("delim")).and_then(LVal::as_str).unwrap_or(":").to_string();
    let delim = delim.as_str();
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

    let mut env_t: BTreeMap<Option<String>, i64> = BTreeMap::new();
    for (j, p) in env_a.iter().enumerate() {
        env_t.entry(p.clone()).or_insert(j as i64 + 1);
    }
    let max_idx = env_a.len() as i64;
    let mut seen = std::collections::BTreeSet::new();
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
