//! Port of src/DirTree.lua.
//!
//! Walks each mpath. dirT = {fileT, dirT, defaultT, defaultA} is the raw
//! tree that ModuleA groups into moduleT, so it stays `LTbl`.

use crate::lval::{array, LKey, LTbl, LVal};
use crate::mrc::MRC;
use crate::mrc_load::mrc_load;
use crate::tools::file_ops::{barefilename, dirname, is_dir, path_join};
use crate::tools::lua_pattern::{find, gsub};
use crate::tools::{cosmic, dbg};
use crate::utils::{accept_fn, extract_full_name};
use std::fs::Metadata;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::sync::OnceLock;

/// One dirA element: {mpath, dirT, brokenA}.
#[derive(Debug, Clone, Default)]
pub struct DirEntry {
    pub mpath: String,
    pub dir_t: LTbl,
    /// brokenA entries {fullName, fn, mpath, barefn, issue}; None if empty.
    pub broken_a: Option<Vec<LTbl>>,
}

#[derive(Debug, Clone, Default)]
pub struct DirTree {
    dir_a: Vec<DirEntry>, // __dirA
}

impl DirTree {
    /// DirTree:new(mpathA)
    pub fn new(mpath_a: &[String]) -> DirTree {
        DirTree { dir_a: build(mpath_a) }
    }
    /// DirTree:dirA()
    pub fn dir_a(&self) -> &[DirEntry] {
        &self.dir_a
    }
}

/// `user_id` (posix.getuid()).
/// shortcut: owner of /proc/self (Linux only); elsewhere we act as non-root.
fn user_id() -> u32 {
    static UID: OnceLock<u32> = OnceLock::new();
    *UID.get_or_init(|| std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(u32::MAX))
}

/// s_defaultFnT
fn default_idx(f: &str) -> Option<i64> {
    match f {
        "default" => Some(1),
        ".modulerc.lua" => Some(2),
        ".modulerc" => Some(3),
        ".version" => Some(4),
        _ => None,
    }
}

/// Lua `%s`.
fn is_lua_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// l_hasLeadingOrTrailingWS(fn)
fn has_leading_or_trailing_ws(f: &str) -> bool {
    let b = f.as_bytes();
    b.first().is_some_and(|c| is_lua_space(*c)) || b.last().is_some_and(|c| is_lua_space(*c))
}

/// l_keepFile(fn)
fn keep_file(f: &str) -> bool {
    if default_idx(f).is_some() {
        return true;
    }
    const S_IGNORE: [&str; 7] = [".", "..", ".git", ".gitignore", ".svn", ".lua", ".DS_Store"];
    let b = f.as_bytes();
    let (first, last) = (b.first().copied(), b.last().copied());
    if S_IGNORE.contains(&f)
        || last == Some(b'~')
        || first == Some(b'#')
        || last == Some(b'#')
        || b.starts_with(b".#")
        || b.starts_with(b"__")
    {
        return false;
    }
    if first == Some(b'.') && b.ends_with(b".swp") {
        return false;
    }
    if let Some(LVal::Tbl(patt_a)) = cosmic::value_lval("LMOD_FILE_IGNORE_PATTERNS") {
        for patt in patt_a.values().filter_map(LVal::as_str) {
            if find(f, patt, 1, false).is_some() {
                return false;
            }
        }
    }
    true
}

/// l_checkValidTCLModulefileReal(fn): the first 20 bytes start with "#%Module".
fn check_valid_tcl_modulefile(f: &str) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(crate::tools::bytes::path(f)) else { return false };
    let mut buf = Vec::new();
    let _ = file.take(20).read_to_end(&mut buf);
    buf.starts_with(b"#%Module")
}

/// l_walk_link(path): follow one level of symlink.
fn walk_link(path: &str) -> Option<String> {
    let attr = std::fs::symlink_metadata(crate::tools::bytes::path(path)).ok()?;
    if attr.file_type().is_symlink() {
        let rl = std::fs::read_link(crate::tools::bytes::path(path)).ok()?;
        return Some(path_join(&[&dirname(path), &rl.to_string_lossy()]));
    }
    Some(path.to_string())
}

fn set(t: &mut LTbl, k: &str, v: impl Into<LVal>) {
    t.insert(k.into(), v.into());
}

/// `f:find("%.lua$")`: start of ".lua" (1-based) or nil.
fn lua_ext(f: &str) -> Option<i64> {
    f.ends_with(".lua").then(|| f.len() as i64 - 3)
}

/// l_versionFile(mrc, mpath, defaultA): sort by defaultIdx and set the
/// value of the first entry (the one that counts).
fn version_file(mpath: &str, mut default_a: Vec<LTbl>) -> Vec<LTbl> {
    dbg::start(&["DirTree:l_versionFile(mrc, mpath, defaultA)"]);
    let idx = |t: &LTbl| match t.get(&"defaultIdx".into()) {
        Some(LVal::Int(i)) => *i,
        _ => 0,
    };
    default_a.sort_by_key(idx);
    let s = |t: &LTbl, k: &str| t.get(&k.into()).and_then(LVal::as_str).unwrap_or("").to_string();
    let first = &default_a[0];
    let path = s(first, "fn");
    let value = if s(first, "barefn") == "default" {
        let target = walk_link(&path).unwrap_or(path);
        LVal::Str(gsub(&barefilename(&target), "%.lua$", ""))
    } else {
        let mod_a = mrc_load(&path);
        // shortcut: Lua passes nil for a top-level file; we pass "".
        let name = find(&s(first, "fullName"), "(.*)/.*", 1, false).map(|(_, _, c)| c[0].as_str()).unwrap_or_default();
        let mrc = MRC::singleton();
        let v = mrc.borrow_mut().parse_mod_a_for_module_a(&name, mpath, &mod_a);
        v.map(LVal::Str).unwrap_or(LVal::Bool(false))
    };
    set(&mut default_a[0], "value", value);
    dbg::fini("DirTree:l_versionFile");
    default_a
}

/// The kind of `lfs.attributes(file).mode`.
fn mode(attr: &Metadata) -> &'static str {
    let ft = attr.file_type();
    if ft.is_dir() {
        "directory"
    } else if ft.is_file() {
        "file"
    } else if ft.is_symlink() {
        "link"
    } else {
        "other"
    }
}

/// l_walk(mrc, mpath, path, dirA, fileT, brokenA, regularFn) -> (defaultA, regularFn)
fn walk(
    mpath: &str,
    path: &str,
    dir_a: &mut Vec<String>,
    file_t: &mut LTbl,
    broken_a: &mut Vec<LTbl>,
    mut regular_fn: i64,
) -> (Vec<LTbl>, i64) {
    dbg::start(&["DirTree: l_walk(mrc,mpath:\"", mpath, "\", path:\"", path, "\", dirA, fileT, brokenA, regularFn)"]);
    let mut default_a = Vec::new();
    // Not a directory or no rx access: read_dir fails or the entries cannot be stat'ed.
    let rd = match (std::fs::metadata(crate::tools::bytes::path(path)), std::fs::read_dir(crate::tools::bytes::path(path))) {
        (Ok(a), Ok(rd)) if a.is_dir() => rd,
        _ => {
            dbg::fini("DirTree: l_walk");
            return (default_a, regular_fn);
        }
    };
    let uid = user_id();

    for entry in rd.flatten() {
        let f = crate::tools::bytes::decode_os(&entry.file_name());
        if !keep_file(&f) {
            continue;
        }
        let file = path_join(&[path, &f]);
        let attr = if f == "default" { std::fs::symlink_metadata(crate::tools::bytes::path(&file)) } else { std::fs::metadata(crate::tools::bytes::path(&file)) };
        let Ok(attr) = attr else { continue };
        let kind = mode(&attr);
        let perm = attr.permissions().mode();

        if attr.uid() == 0 && uid == 0 && perm & 0o004 == 0 {
            continue;
        }

        if kind == "directory" {
            if uid == 0 || perm & 0o500 == 0o500 {
                dir_a.push(file);
            }
        } else if kind == "file" || kind == "link" {
            let dflt_idx = default_idx(&f);
            let full_name = extract_full_name(mpath, &file);
            if has_leading_or_trailing_ws(&f) {
                let mut t = LTbl::new();
                set(&mut t, "fullName", full_name);
                set(&mut t, "fn", file);
                set(&mut t, "mpath", mpath);
                set(&mut t, "barefn", f);
                set(&mut t, "issue", "hasSpaces");
                broken_a.push(t);
            } else if let Some(dflt_idx) = dflt_idx {
                let lua_ext = lua_ext(&f);
                if f != "default" && lua_ext.is_none() && attr.len() > 0 && !check_valid_tcl_modulefile(&file) {
                    continue;
                }
                let mut t = LTbl::new();
                set(&mut t, "fullName", full_name.as_str());
                set(&mut t, "fn", file.as_str());
                set(&mut t, "mpath", mpath);
                if let Some(e) = lua_ext {
                    set(&mut t, "luaExt", e);
                }
                set(&mut t, "barefn", f.as_str());
                set(&mut t, "defaultIdx", dflt_idx);
                set(&mut t, "value", false);
                default_a.push(t);
                if f == "default" && kind == "file" {
                    let mut t = LTbl::new();
                    set(&mut t, "fn", file);
                    set(&mut t, "canonical", f);
                    set(&mut t, "mpath", mpath);
                    file_t.insert(full_name.into(), t.into());
                }
            } else if !file_t
                .get(&LKey::from(full_name.as_str()))
                .and_then(LVal::as_tbl)
                .is_some_and(|t| t.contains_key(&"luaExt".into()))
            {
                let lua_ext = lua_ext(&f);
                if (uid == 0 || perm & 0o400 != 0) && accept_fn(&file) && (lua_ext.is_some() || check_valid_tcl_modulefile(&file)) {
                    let mut t = LTbl::new();
                    set(&mut t, "fn", file);
                    set(&mut t, "canonical", gsub(&f, "%.lua$", ""));
                    set(&mut t, "mpath", mpath);
                    if let Some(e) = lua_ext {
                        set(&mut t, "luaExt", e);
                    }
                    if f.starts_with(".version") || f.starts_with(".modulerc") {
                        set(&mut t, "dot_version", 1);
                    }
                    file_t.insert(full_name.into(), t.into());
                } else if !f.starts_with('.') {
                    regular_fn += 1;
                }
            }
        }
    }
    if !default_a.is_empty() {
        default_a = version_file(mpath, default_a);
    }
    dbg::fini("DirTree: l_walk");
    (default_a, regular_fn)
}

fn is_empty_at(t: &LTbl, k: &str) -> bool {
    t.get(&k.into()).and_then(LVal::as_tbl).is_none_or(|x| x.is_empty())
}

/// l_walk_tree(mrc, mpath, pathIn, dirT, brokenA, regularFn) -> regularFn
fn walk_tree(mpath: &str, path_in: &str, dir_t: &mut LTbl, broken_a: &mut Vec<LTbl>, regular_fn: i64) -> i64 {
    let mut dir_a = Vec::new();
    let mut file_t = LTbl::new();
    let (default_a, mut regular_fn) = walk(mpath, path_in, &mut dir_a, &mut file_t, broken_a, regular_fn);

    // l_find_default: defaultA is sorted, so the first entry is the marked default.
    let default_t = default_a.first().cloned().unwrap_or_default();
    set(dir_t, "fileT", file_t);
    set(dir_t, "defaultA", array(default_a.into_iter().map(LVal::Tbl)));
    set(dir_t, "defaultT", default_t);

    let mut sub_dir_t = LTbl::new();
    for path in &dir_a {
        let full_name = extract_full_name(mpath, path);
        let mut t = LTbl::new();
        regular_fn = walk_tree(mpath, path, &mut t, broken_a, regular_fn);
        // if the directory is empty or bad symlinks then do not save it
        if is_empty_at(&t, "dirT") && is_empty_at(&t, "fileT") {
            sub_dir_t.remove(&LKey::from(full_name));
        } else {
            sub_dir_t.insert(full_name.into(), t.into());
        }
    }
    set(dir_t, "dirT", sub_dir_t);
    regular_fn
}

/// l_build(mpathA)
fn build(mpath_a: &[String]) -> Vec<DirEntry> {
    dbg::start(&["DirTree: l_build(mpathA)"]);
    let mut dir_a = Vec::new();
    let _mrc = MRC::singleton();

    for mpath in mpath_a {
        if !is_dir(mpath) {
            continue;
        }
        let mut dir_t = LTbl::new();
        let mut broken_a = Vec::new();
        let regular_fn = walk_tree(mpath, mpath, &mut dir_t, &mut broken_a, 0);
        if regular_fn > 100 {
            let msg = crate::tools::i18n::msg_args(&[
                ("msg", "w_Too_Many_RegularFn".into()),
                ("mpath", mpath.as_str().into()),
                ("regularFn", regular_fn.to_string().into()),
            ]);
            crate::main_control::mcp().warning(&msg);
        }
        let broken_a = (!broken_a.is_empty()).then_some(broken_a);
        dir_a.push(DirEntry { mpath: mpath.clone(), dir_t, broken_a });
    }
    dbg::fini("DirTree: l_build");
    dir_a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_file_rules() {
        for f in ["default", ".version", ".modulerc", ".modulerc.lua", "1.0", "1.0.lua", " x"] {
            assert!(keep_file(f), "{f}");
        }
        for f in [".git", ".svn", ".lua", "a~", "#a", "a#", ".#a", "__init", ".x.swp", ".DS_Store"] {
            assert!(!keep_file(f), "{f}");
        }
        assert!(has_leading_or_trailing_ws(" a") && has_leading_or_trailing_ws("a\t") && !has_leading_or_trailing_ws("a b"));
        assert_eq!(lua_ext("1.0.lua"), Some(4));
        assert_eq!(lua_ext("1.0"), None);
    }
}
