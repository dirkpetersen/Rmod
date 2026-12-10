//! Port of src/collectionFileA.lua.

use crate::lval::{LKey, LTbl, LVal};
use crate::tools::dbg;
use crate::tools::file_ops::path_join;
use crate::tools::lua_pattern::{find, gsub_n};
use crate::tools::string_utils::escape;
use crate::utils::{build_full_name, extract_version};

/// One entry of `fileA` built by collectFileA (fixed shape).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileEntry {
    pub sn: String,
    /// `fullName`
    pub full_name: String,
    pub version: String,
    pub fn_: String,
    /// `wV`: weighted version string.
    pub w_v: String,
    /// `pV`: parsed version string.
    pub p_v: String,
    pub mpath: String,
    /// `dotHiddenCanonVs`: set when LMOD_DOT_HIDDEN_LOAD_ALIAS matched.
    pub dot_hidden_canon_vs: Option<String>,
}

fn field(vv: &LVal, k: &str) -> String {
    vv.as_tbl().and_then(|t| t.get(&k.into())).map(LVal::to_lua_string).unwrap_or_default()
}

fn entry(sn: &str, full_name: String, version: String, vv: &LVal) -> FileEntry {
    FileEntry {
        sn: sn.to_string(),
        full_name,
        version,
        fn_: field(vv, "fn"),
        w_v: field(vv, "wV"),
        p_v: field(vv, "pV"),
        mpath: field(vv, "mpath"),
        dot_hidden_canon_vs: None,
    }
}

fn non_empty<'a>(v: &'a LTbl, k: &str) -> Option<&'a LTbl> {
    v.get(&k.into()).and_then(LVal::as_tbl).filter(|t| !t.is_empty())
}

/// `k:gsub("^" .. sn:escape() .. "/", "")`
fn strip_sn(k: &str, sn: &str) -> String {
    gsub_n(k, &format!("^{}/", escape(sn)), "", None).0
}

/// l_normalizeDotHiddenVersion(versionStr): drop one leading '.' per segment.
fn normalize_dot_hidden_version(version_str: &str) -> String {
    version_str
        .split('/')
        .filter(|p| !p.is_empty())
        .map(|p| p.strip_prefix('.').unwrap_or(p))
        .collect::<Vec<_>>()
        .join("/")
}

/// collectFileA(sn, versionStr, extended_default, v, fileA): append the
/// modulefiles of moduleT entry `v` (`fileT`, `dirT`) that match `version_str`.
pub fn collect_file_a(sn: &str, version_str: Option<&str>, extended_default: &str, v: &LTbl, file_a: &mut Vec<FileEntry>) {
    dbg::start(&["collectFileA(sn: \"", sn, "\", versionStr: ", version_str.unwrap_or("nil"), ", v,fileA)"]);
    if let Some(file_t) = non_empty(v, "fileT") {
        let mut found = false;
        match version_str {
            Some(vs) if vs != "default" || file_t.contains_key(&"default".into()) => {
                let k = path_join(&[sn, vs]);
                dbg::print(&["k: ", &k, "\n"]);
                if let Some(vv) = file_t.get(&LKey::Str(k)) {
                    file_a.push(entry(sn, build_full_name(sn, Some(vs)), vs.to_string(), vv));
                    dbg::fini("collectFileA exact match");
                    return;
                }

                if crate::tools::cosmic::yes("LMOD_DOT_HIDDEN_LOAD_ALIAS") {
                    let target_norm = normalize_dot_hidden_version(vs);
                    let sn_prefix = format!("{sn}/");
                    let mut cand: Option<(&str, &LVal)> = None;
                    for (fk, fvv) in file_t {
                        let LKey::Str(fk) = fk else { continue };
                        let Some(v_from_key) = fk.strip_prefix(&sn_prefix) else { continue };
                        if normalize_dot_hidden_version(v_from_key) == target_norm {
                            if cand.is_some() {
                                // ambiguous
                                cand = None;
                                break;
                            }
                            cand = Some((fk, fvv));
                        }
                    }
                    if let Some((cand_k, cand_vv)) = cand {
                        // versionStr is the user's logical spec (e.g. 1.2); canonVs is the
                        // key segment (e.g. .1.2). Keep both so exact-match uses logical
                        // version for entry.version == versionStr while MT fullName uses canonVs.
                        let canon_vs = strip_sn(cand_k, sn);
                        let mut e = entry(sn, build_full_name(sn, Some(&canon_vs)), vs.to_string(), cand_vv);
                        e.dot_hidden_canon_vs = Some(canon_vs);
                        file_a.push(e);
                        dbg::fini("collectFileA dot-hidden alias");
                        return;
                    }
                }

                if extended_default == "yes" {
                    let bnd_pat = "[-+_.=a-zA-Z]";
                    let last = vs.get(vs.len().saturating_sub(1)..).unwrap_or("");
                    let extra = if find(last, bnd_pat, 1, false).is_none() { "[-+_.=/]" } else { "" };
                    let key_pat = format!("{}{extra}.*", escape(&path_join(&[sn, vs])));
                    for (k, vvv) in file_t {
                        let LKey::Str(k) = k else { continue };
                        let hit = find(k, &key_pat, 1, false).is_some();
                        dbg::print(&["k: ", k, ", keyPat: ", &key_pat, " k:find(keyPat): ", if hit { "true" } else { "nil" }, "\n"]);
                        if hit {
                            found = true;
                            file_a.push(entry(sn, k.clone(), strip_sn(k, sn), vvv));
                        }
                    }
                }

                if found && non_empty(v, "dirT").is_none() {
                    // We can return if we found something and there are no entries in v.dirT
                    dbg::fini("collectFileA via found or versionStr ~= \"default\"");
                    return;
                }
            }
            _ => {
                dbg::print(&["Adding v.fileT to fileA\n"]);
                for (full_name, vv) in file_t {
                    let LKey::Str(full_name) = full_name else { continue };
                    let version = extract_version(full_name, sn).unwrap_or_default();
                    file_a.push(entry(sn, full_name.clone(), version, vv));
                }
            }
        }
    }
    if let Some(dir_t) = non_empty(v, "dirT") {
        for (k, vv) in dir_t {
            if let (LKey::Str(k), LVal::Tbl(vv)) = (k, vv) {
                dbg::print(&["k: ", k, "\n"]);
                collect_file_a(sn, version_str, extended_default, vv, file_a);
            }
        }
    }
    dbg::fini("collectFileA");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(fn_: &str) -> LVal {
        let mut t = LTbl::new();
        t.insert("fn".into(), fn_.into());
        t.insert("wV".into(), "w".into());
        t.insert("pV".into(), "p".into());
        t.insert("mpath".into(), "/mp".into());
        LVal::Tbl(t)
    }

    #[test]
    fn extended_default_matches_prefix() {
        crate::my_globals::init_cosmic();
        let mut file_t = LTbl::new();
        file_t.insert("gcc/12.1".into(), file("/mp/gcc/12.1.lua"));
        file_t.insert("gcc/12.10".into(), file("/mp/gcc/12.10.lua"));
        file_t.insert("gcc/13".into(), file("/mp/gcc/13.lua"));
        let mut v = LTbl::new();
        v.insert("fileT".into(), LVal::Tbl(file_t));
        let mut a = Vec::new();
        // "12" ends in a digit, so the next char must be a boundary: 12.1, 12.10 match.
        collect_file_a("gcc", Some("12"), "yes", &v, &mut a);
        let names: Vec<_> = a.iter().map(|e| (e.full_name.as_str(), e.version.as_str())).collect();
        assert_eq!(names, [("gcc/12.1", "12.1"), ("gcc/12.10", "12.10")]);
        assert_eq!(a[0].fn_, "/mp/gcc/12.1.lua");
        assert_eq!(a[0].mpath, "/mp");
        let mut a = Vec::new();
        collect_file_a("gcc", Some("12"), "no", &v, &mut a);
        assert!(a.is_empty());
    }

    #[test]
    fn dot_hidden_normalize() {
        assert_eq!(normalize_dot_hidden_version(".1.2/.x"), "1.2/x");
        assert_eq!(normalize_dot_hidden_version(""), "");
        assert_eq!(strip_sn("a-b/1.0", "a-b"), "1.0");
    }
}
