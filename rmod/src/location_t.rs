//! Port of src/LocationT.lua.
//!
//! locationT: sn -> {fileT, dirT}, merged over all mpaths (moduleT shape,
//! so `LTbl`).

use crate::collection_file_a::collect_file_a;
use crate::lval::{LKey, LTbl, LVal};
use crate::module_a::{entries, has, sget, tget, tget_mut, FileA, MpathEntry};
use crate::tools::file_ops::path_join;
use crate::tools::lua_pattern::lmatch;
use crate::tools::{cosmic, dbg};

#[derive(Debug, Clone, Default)]
pub struct LocationT {
    location_t: LTbl, // __locationT
}

fn node(file_t: Option<&LTbl>, dir_t: Option<&LTbl>) -> LTbl {
    let mut t = LTbl::new();
    if let Some(f) = file_t {
        t.insert("fileT".into(), f.clone().into());
    }
    if let Some(d) = dir_t {
        t.insert("dirT".into(), d.clone().into());
    }
    t
}

/// l_merge_locationT(origT, lctnT, v): later mpaths add files with a higher
/// wV and add their directories.
fn merge_location_t(orig: bool, mut lctn_t: LTbl, v: &LTbl) -> LTbl {
    if has(v, "fileT") {
        match tget_mut(&mut lctn_t, "fileT").filter(|_| orig) {
            None => {
                let empty = LTbl::new();
                lctn_t = node(tget(v, "fileT"), Some(tget(&lctn_t, "dirT").unwrap_or(&empty)));
            }
            Some(file_t) => {
                for (k, vv) in entries(v, "fileT") {
                    let newer = match tget(file_t, k) {
                        None => true,
                        Some(old) => sget(vv, "wV").unwrap_or("") > sget(old, "wV").unwrap_or(""),
                    };
                    if newer {
                        file_t.insert(k.into(), vv.clone().into());
                    }
                }
            }
        }
    }
    if has(v, "dirT") {
        if !orig {
            // Lua drops the fileT set above here.
            lctn_t = node(None, tget(v, "dirT"));
        } else {
            if tget(&lctn_t, "dirT").is_none() {
                lctn_t.insert("dirT".into(), LTbl::new().into());
            }
            let dir_t = tget_mut(&mut lctn_t, "dirT").expect("dirT");
            for (k, vv) in entries(v, "dirT") {
                let new_orig = tget(dir_t, k).cloned();
                let merged = merge_location_t(new_orig.is_some(), new_orig.unwrap_or_default(), vv);
                dir_t.insert(k.into(), merged.into());
            }
        }
    }
    lctn_t
}

/// l_build(moduleA)
fn build(module_a: &[MpathEntry]) -> LTbl {
    let mut location_t = LTbl::new();
    let Some(first) = module_a.first() else { return location_t };
    let empty = LTbl::new();
    for (sn, v) in &first.t {
        let LVal::Tbl(v) = v else { continue };
        if has(v, "fileT") {
            location_t.insert(sn.clone(), node(tget(v, "fileT"), Some(&empty)).into());
        } else if has(v, "dirT") {
            location_t.insert(sn.clone(), node(Some(&empty), tget(v, "dirT")).into());
        }
    }
    for e in &module_a[1..] {
        for (sn, v) in &e.t {
            let LVal::Tbl(v) = v else { continue };
            let orig = location_t.get(sn).and_then(LVal::as_tbl).cloned();
            let merged = merge_location_t(orig.is_some(), orig.unwrap_or_default(), v);
            location_t.insert(sn.clone(), merged.into());
        }
    }
    location_t
}

impl LocationT {
    /// LocationT:new(moduleA)
    pub fn new(module_a: &[MpathEntry]) -> LocationT {
        dbg::start(&["LocationT:new(moduleA)"]);
        let o = LocationT { location_t: build(module_a) };
        dbg::fini("LocationT:new");
        o
    }
    /// LocationT:locationT()
    pub fn location_t(&self) -> &LTbl {
        &self.location_t
    }
    /// LocationT:search(name): (sn, versionStr, fileA); None if not found.
    pub fn search(&self, name: &str) -> Option<(String, Option<String>, FileA)> {
        dbg::start(&["LocationT:search(", name, ")"]);
        let location_t = &self.location_t;
        if location_t.is_empty() {
            dbg::print(&["next(locationT) == nil\n"]);
            dbg::fini("LocationT:search");
            return None;
        }

        // Find sn from name: drop "/version" parts until it is in locationT.
        let mut sn = name.to_string();
        let mut idx: Option<usize> = None;
        let mut v = loop {
            if let Some(v) = tget(location_t, &sn) {
                break v;
            }
            idx = lmatch(&sn, "^.*()/", 1).and_then(|c| c[0].as_str().parse().ok());
            let Some(i) = idx else {
                dbg::fini("LocationT:search");
                return None;
            };
            sn.truncate(i - 1);
        };

        if v.get(&LKey::from("dirT")).is_none() {
            dbg::print(&["sn: ", &sn, "\n"]);
            dbg::fini("LocationT:search");
            let msg = crate::tools::i18n::msg_args(&[("msg", "e_LocationT_Srch".into())]);
            crate::main_control::mcp().error(&msg);
            return None;
        }

        let version_str = idx.map(|i| name.get(i..).unwrap_or("").to_string());

        // Walk down dirT along the version parts.
        let mut full_str = version_str.clone();
        if let Some(version_str) = &version_str {
            let mut jdx = 0;
            loop {
                let (v_str, done) = match version_str[jdx..].find('/') {
                    None => (version_str.as_str(), true),
                    Some(p) => {
                        jdx += p + 1;
                        (&version_str[..jdx - 1], false)
                    }
                };
                let key = path_join(&[&sn, v_str]);
                match tget(v, "dirT").and_then(|d| tget(d, &key)) {
                    Some(value) => {
                        v = value;
                        if v_str == version_str {
                            full_str = None;
                        }
                    }
                    None => break,
                }
                if done {
                    break;
                }
            }
        }
        dbg::print(&["sn:", &sn, ", versionStr: ", version_str.as_deref().unwrap_or("false"), "\n"]);

        let extended_default = cosmic::value("LMOD_EXTENDED_DEFAULT").unwrap_or_default();
        let mut block = Vec::new();
        collect_file_a(&sn, full_str.as_deref(), &extended_default, v, &mut block);
        dbg::fini("LocationT:search");
        Some((sn, version_str, vec![block]))
    }
}
