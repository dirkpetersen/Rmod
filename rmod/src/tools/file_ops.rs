//! Port of tools/fileOps.lua.

// ---- core helpers ported in phase 0 (owner: core) ----

use crate::tools::lua_pattern::{find, gsub};
use crate::tools::string_utils::{split, trim};

/// `pathJoin(...)`; empty parts are skipped.
pub fn path_join(parts: &[&str]) -> String {
    let mut a: Vec<String> = Vec::new();
    for (i, v) in parts.iter().enumerate() {
        if v.is_empty() {
            continue;
        }
        let mut v = v.to_string();
        if v.starts_with('/') && i > 0 {
            v = v[1..].to_string();
        }
        v = gsub(&v, "//+", "/");
        if v.ends_with('/') {
            if v.len() > 1 {
                v.pop();
            } else if i == 0 {
                v = "/".into();
            } else {
                v.clear();
            }
        }
        if !v.is_empty() {
            a.push(v);
        }
    }
    path_regularize(&a.join("/"), false)
}

/// `pathJoin_w_spaces(...)`: trims each part, then `path_join`.
pub fn path_join_w_spaces(parts: &[&str]) -> String {
    let a: Vec<String> = parts.iter().filter(|v| !v.is_empty()).map(|v| trim(v)).collect();
    path_join(&a.iter().map(String::as_str).collect::<Vec<_>>())
}

/// `path_regularize(value, full)`.
pub fn path_regularize(value: &str, full: bool) -> String {
    if value.is_empty() {
        return String::new();
    }
    let double_slash = find(value, "[^/]//$", 1, false).is_some();
    let mut value = gsub(value, "//+", "/");
    value = gsub(&value, "/%./", "/");
    value = gsub(&value, "/$", "");
    if value.starts_with('~') {
        value = std::env::var("HOME").unwrap_or_else(|_| "~".into()) + &value[1..];
    }
    let aa = split(&value, "/");
    let num = aa.len();
    let mut a: Vec<String> = Vec::new();
    let mut icnt = 2;
    if aa[0] == "." {
        for (i, d) in aa.iter().enumerate().skip(1) {
            if d != "." {
                icnt = i + 1;
                break;
            }
            icnt += 1;
        }
        a.push(if icnt > num { ".".into() } else { aa[icnt - 1].clone() });
        icnt += 1;
    } else {
        a.push(aa[0].clone());
    }
    for dir in aa.iter().skip(icnt - 1) {
        if full && dir == ".." && a.last().map(String::as_str) != Some("..") {
            a.pop();
        } else if dir != "." {
            a.push(dir.clone());
        }
    }
    let mut value = a.join("/");
    if double_slash {
        value.push_str("//");
    }
    value
}

/// Lua `os.date()` (C locale `%c`).
// shortcut: shells out to date(1); fine for cache-file headers.
pub fn os_date() -> String {
    std::process::Command::new("date")
        .arg("+%a %b %e %H:%M:%S %Y")
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod core_tests {
    use super::*;

    #[test]
    fn path_helpers() {
        assert_eq!(path_join(&["/a/", "/b//c/", "", "d"]), "/a/b/c/d");
        assert_eq!(path_join(&["/", "x"]), "/x");
        assert_eq!(path_regularize("/a//b/./c/", false), "/a/b/c");
        assert_eq!(path_regularize("./././a/b", false), "a/b");
        assert_eq!(path_regularize("/a/b/../c", true), "/a/c");
        assert_eq!(path_regularize("/a/b//", false), "/a/b//");
        assert_eq!(path_join_w_spaces(&[" /a ", "b "]), "/a/b");
    }
}

// ---- rest of tools/fileOps.lua ----

/// `findInPath(exec, path)` -> (full command or "unknown_path_for_<exec>", found).
/// `path` None means $PATH.
pub fn find_in_path(exec: Option<&str>, path: Option<&str>) -> (String, bool) {
    todo!("fileOps.lua:findInPath {exec:?}{path:?}")
}

/// `find_exec_path(exec, path)`: like find_in_path; None when not found or "none".
pub fn find_exec_path(exec: Option<&str>, path: Option<&str>) -> Option<String> {
    todo!("fileOps.lua:find_exec_path {exec:?}{path:?}")
}

/// `isDir(path)`: follows a symlink to a directory.
pub fn is_dir(path: &str) -> bool {
    todo!("fileOps.lua:isDir {path}")
}

/// `isFile(fn)`: regular file or link.
pub fn is_file(fname: &str) -> bool {
    todo!("fileOps.lua:isFile {fname}")
}

/// `exists(fn)`
pub fn exists(fname: &str) -> bool {
    todo!("fileOps.lua:exists {fname}")
}

/// `isExec(fn)`
pub fn is_exec(fname: &str) -> bool {
    todo!("fileOps.lua:isExec {fname}")
}

/// `dirname(path)`: with trailing '/', "./" when no '/'.
pub fn dirname(path: &str) -> String {
    todo!("fileOps.lua:dirname {path}")
}

/// `extname(path)`: ".ext" or "".
pub fn extname(path: &str) -> String {
    todo!("fileOps.lua:extname {path}")
}

/// `removeExt(path)`
pub fn remove_ext(path: &str) -> String {
    todo!("fileOps.lua:removeExt {path}")
}

/// `barefilename(path)`
pub fn barefilename(path: &str) -> String {
    todo!("fileOps.lua:barefilename {path}")
}

/// `splitFileName(path)` -> (dir with trailing '/', file).
pub fn split_file_name(path: &str) -> (String, String) {
    todo!("fileOps.lua:splitFileName {path}")
}

/// `mkdir_recursive(path)`
pub fn mkdir_recursive(path: &str) {
    todo!("fileOps.lua:mkdir_recursive {path}")
}

/// `dir_walk(path)`: eager form of the Lua coroutine: (dir, dirA, fileA) in walk order.
pub fn dir_walk(path: &str) -> Vec<(String, Vec<String>, Vec<String>)> {
    todo!("fileOps.lua:dir_walk {path}")
}
