//! Port of src/spiderCacheSupport.in.lua.

use crate::lval::{array, LTbl, LVal};
use crate::tools::file_ops::path_regularize;
use crate::tools::lua_pattern::find;
use crate::tools::optiks::{Action, OptType, Optiks, OptiksArgs, OptiksOption};
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use crate::tools::string_utils::{split, trim};
use std::io::Write;

/// One scDescriptT entry: cache dir and its timestamp file.
struct ScDescript {
    dir: String,
    timestamp: Option<String>,
}

pub fn main(args: Vec<String>) -> i32 {
    let opt_tbl = options(&args);
    let get = |k: &str| opt_tbl.get(&k.into()).and_then(LVal::as_str).filter(|s| !s.is_empty()).map(String::from);
    let descript_fn = get("descriptFn");
    let found = descript_fn.as_deref().is_some_and(|f| std::fs::metadata(crate::tools::bytes::path(f)).is_ok_and(|m| m.is_file()));

    let sc_descript_t = if found {
        build_from_descript(descript_fn.as_deref().unwrap_or_default())
    } else if let Some(cache_dirs) = get("cacheDirs") {
        Some(build_from_env_vars(&cache_dirs, get("updateFn").as_deref()))
    } else {
        None
    };
    if let Some(a) = sc_descript_t.filter(|a| !a.is_empty()) {
        let _ = std::io::stdout().write_all(&crate::tools::bytes::encode(&serialize(&a)));
    }
    0
}

/// serializeTbl{indent = true, name = "scDescriptT", value = scDescriptT}
fn serialize(a: &[ScDescript]) -> String {
    let v = array(a.iter().map(|e| {
        let mut t = LTbl::new();
        t.insert("dir".into(), e.dir.clone().into());
        t.insert("timestamp".into(), e.timestamp.clone().map_or(LVal::Bool(false), LVal::Str));
        LVal::Tbl(t)
    }));
    serialize_tbl(&Opts { name: Some("scDescriptT".into()), indent: Some(String::new()), ..Default::default() }, &LVal::Tbl(v))
}

/// buildFromEnvVars(cacheDirs, updateFn)
fn build_from_env_vars(cache_dirs: &str, update_fn: Option<&str>) -> Vec<ScDescript> {
    let update_fn = update_fn.filter(|s| !s.is_empty()).map(String::from);
    split(cache_dirs, ":")
        .iter()
        .map(|dir| ScDescript { dir: path_regularize(dir, false), timestamp: update_fn.clone() })
        .collect()
}

/// buildFromDescript(descriptFn): None if the file cannot be read.
fn build_from_descript(descript_fn: &str) -> Option<Vec<ScDescript>> {
    let Ok(whole) = std::fs::read_to_string(crate::tools::bytes::path(descript_fn)) else {
        let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(&format!("unable open file: {descript_fn}\n")));
        return None;
    };
    let mut out = Vec::new();
    for line in split(&whole, "\n") {
        if find(&line, "^%s*#", 1, false).is_some() || find(&line, "^%s*$", 1, false).is_some() {
            continue;
        }
        let a: Vec<String> = split(&line, ":").iter().map(|v| path_regularize(&trim(v), false)).collect();
        out.push(ScDescript { dir: a[0].clone(), timestamp: a.get(1).cloned() });
    }
    Some(out)
}

fn opt(name: &[&str], dest: &str, action: Action, help: Option<&str>) -> OptiksOption {
    OptiksOption {
        name: name.iter().map(|s| s.to_string()).collect(),
        dest: dest.into(),
        action,
        default: None,
        help: help.map(String::from),
        type_: OptType::String,
        system: false,
    }
}

/// options(): (optTbl, pargs) of the command line.
fn options(args: &[String]) -> LTbl {
    let mut p = Optiks::new(OptiksArgs {
        usage: Some("Usage: spiderCacheSupport [options] descriptFn".into()),
        version: Some("1.0".into()),
        ..Default::default()
    });
    p.add_option(opt(&["-v", "--verbose"], "verbosityLevel", Action::Count, None));
    p.add_option(opt(&["--cacheDirs"], "cacheDirs", Action::Store, Some("Cache directories")));
    p.add_option(opt(&["--updateFn"], "updateFn", Action::Store, Some("last update file")));
    p.add_option(opt(&["--descriptFn"], "descriptFn", Action::Store, Some("Cache Description File")));
    p.parse(args).0
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected strings are the output of src/spiderCacheSupport.in.lua.
    #[test]
    fn env_vars_match_lua() {
        let s = serialize(&build_from_env_vars("/a//b:/c/", Some("")));
        assert_eq!(s, "scDescriptT = {\n  {\n    dir = \"/a/b\",\n    timestamp = false,\n  },\n  {\n    dir = \"/c\",\n    timestamp = false,\n  },\n}\n");
        let s = serialize(&build_from_env_vars("/a", Some("/t/u")));
        assert_eq!(s, "scDescriptT = {\n  {\n    dir = \"/a\",\n    timestamp = \"/t/u\",\n  },\n}\n");
    }

    #[test]
    fn descript_matches_lua() {
        let f = std::env::temp_dir().join(format!("rmod_scdescript_{}", std::process::id()));
        std::fs::write(&f, "# comment\n\n /opt/cache// : /opt/ts/last_update \n/other/cache\n").unwrap();
        let s = serialize(&build_from_descript(f.to_str().unwrap()).unwrap());
        std::fs::remove_file(&f).unwrap();
        assert_eq!(
            s,
            "scDescriptT = {\n  {\n    dir = \"/opt/cache//\",\n    timestamp = \"/opt/ts/last_update\",\n  },\n  {\n    dir = \"/other/cache\",\n    timestamp = false,\n  },\n}\n"
        );
        assert!(build_from_descript("/no/such/file").is_none());
    }
}
