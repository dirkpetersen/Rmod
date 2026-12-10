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
        value = crate::tools::bytes::var("HOME").unwrap_or_else(|_| "~".into()) + &value[1..];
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

use std::os::unix::fs::PermissionsExt;

/// posix.access(path, "x"). shortcut: checks any x bit, not the caller's
/// uid/gid (no libc dependency); upgrade if a site needs exact access(2).
fn access_x(path: &str) -> bool {
    std::fs::metadata(crate::tools::bytes::path(path)).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

/// posix.access(path, "r"): try to open it.
pub(crate) fn access_r(path: &str) -> bool {
    match std::fs::metadata(crate::tools::bytes::path(path)) {
        Ok(m) if m.is_dir() => std::fs::read_dir(crate::tools::bytes::path(path)).is_ok(),
        Ok(_) => std::fs::File::open(crate::tools::bytes::path(path)).is_ok(),
        Err(_) => false,
    }
}

/// posix.access(path, "rx").
pub(crate) fn access_rx(path: &str) -> bool {
    access_r(path) && access_x(path)
}

/// Split "cmd args" at the first blank: (cmd, " args").
fn split_cmd(exec: &str) -> (String, String) {
    match exec.find(' ') {
        Some(i) => (exec[..i].to_string(), exec[i..].to_string()),
        None => (exec.to_string(), String::new()),
    }
}

/// `findInPath(exec, path)` -> (full command or "unknown_path_for_<exec>", found).
/// `path` None means $PATH.
pub fn find_in_path(exec: Option<&str>, path: Option<&str>) -> (String, bool) {
    let result = format!("unknown_path_for_{}", exec.unwrap_or("unknown"));
    let Some(exec) = exec else { return (result, false) };
    let exec = trim(exec);
    let (cmd, tail) = split_cmd(&exec);
    if cmd.contains('/') {
        return if access_x(&cmd) && !is_dir(&cmd) { (exec, true) } else { (result, false) };
    }
    let path = path.map(String::from).or_else(|| crate::tools::bytes::var("PATH").ok()).unwrap_or_default();
    for dir in split(&path, ":") {
        let fullcmd = path_join(&[&dir, &cmd]);
        // Lua tests isDir(cmd) here, not isDir(fullcmd); kept.
        if access_x(&fullcmd) && !is_dir(&cmd) {
            return (fullcmd + &tail, true);
        }
    }
    (result, false)
}

/// `find_exec_path(exec, path)`: like find_in_path; None when not found or "none".
pub fn find_exec_path(exec: Option<&str>, path: Option<&str>) -> Option<String> {
    let exec = exec?;
    if exec.is_empty() || exec.to_lowercase() == "none" {
        return None;
    }
    let exec = trim(exec);
    let (cmd, tail) = split_cmd(&exec);
    if cmd.contains('/') {
        return (access_x(&cmd) && !is_dir(&cmd)).then_some(exec);
    }
    let path = path.map(String::from).or_else(|| crate::tools::bytes::var("PATH").ok()).unwrap_or_default();
    split(&path, ":").into_iter().map(|dir| path_join(&[&dir, &cmd])).find(|f| access_x(f) && !is_dir(f)).map(|f| f + &tail)
}

/// `isDir(path)`: follows a symlink to a directory.
pub fn is_dir(path: &str) -> bool {
    std::fs::metadata(crate::tools::bytes::path(path)).is_ok_and(|m| m.is_dir())
}

/// `isFile(fn)`: regular file, or a link that resolves (even to a directory, like Lua).
pub fn is_file(fname: &str) -> bool {
    match std::fs::symlink_metadata(crate::tools::bytes::path(fname)) {
        Ok(m) if m.is_dir() => false,
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(crate::tools::bytes::path(fname)).is_ok(),
        Ok(_) => true,
        Err(_) => false,
    }
}

/// `exists(fn)`
pub fn exists(fname: &str) -> bool {
    match std::fs::symlink_metadata(crate::tools::bytes::path(fname)) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(crate::tools::bytes::path(fname)).is_ok(),
        Ok(_) => true,
        Err(_) => false,
    }
}

/// `isExec(fn)`: access(fn, "rx").
pub fn is_exec(fname: &str) -> bool {
    access_rx(fname)
}

/// Byte index just after the last '/' (end of Lua `path:find(".*/")`).
fn after_last_slash(path: &str) -> Option<usize> {
    path.rfind('/').map(|i| i + 1)
}

/// Index of the extension dot: last '.' at or after the last '/'.
fn ext_dot(path: &str) -> Option<usize> {
    let start = after_last_slash(path).map(|j| j - 1).unwrap_or(0);
    path[start..].rfind('.').map(|i| start + i)
}

/// `dirname(path)`: with trailing '/', "./" when no '/'.
pub fn dirname(path: &str) -> String {
    match after_last_slash(path) {
        Some(j) => path[..j].to_string(),
        None => "./".to_string(),
    }
}

/// `extname(path)`: ".ext" or "".
pub fn extname(path: &str) -> String {
    ext_dot(path).map(|i| path[i..].to_string()).unwrap_or_default()
}

/// `removeExt(path)`
pub fn remove_ext(path: &str) -> String {
    ext_dot(path).map(|i| path[..i].to_string()).unwrap_or_else(|| path.to_string())
}

/// `barefilename(path)`
pub fn barefilename(path: &str) -> String {
    after_last_slash(path).map(|j| path[j..].to_string()).unwrap_or_else(|| path.to_string())
}

/// `splitFileName(path)` -> (dir with trailing '/', file).
pub fn split_file_name(path: &str) -> (String, String) {
    (dirname(path), barefilename(path))
}

/// `mkdir_recursive(path)`
pub fn mkdir_recursive(path: &str) {
    let mut a: Vec<String> = Vec::new();
    let rest = match path.strip_prefix('/') {
        Some(r) => {
            a.push("/".into());
            r
        }
        None => path,
    };
    for v in split(rest, "/") {
        a.push(v);
        let d = a.join("/");
        if !is_dir(&d) {
            let _ = std::fs::create_dir(&d);
        }
    }
}

/// l_walk_dir: (dirA, fileA) in readdir order.
fn walk_dir(path: &str) -> (Vec<String>, Vec<String>) {
    let (mut dir_a, mut file_a) = (Vec::new(), Vec::new());
    if is_dir(path) && access_x(path) {
        for e in std::fs::read_dir(crate::tools::bytes::path(path)).into_iter().flatten().flatten() {
            let file = crate::tools::bytes::decode_os(&e.file_name());
            if is_dir(&path_join(&[path, &file])) {
                dir_a.push(file);
            } else {
                file_a.push(file);
            }
        }
    }
    (dir_a, file_a)
}

/// `dir_walk(path)`: eager form of the Lua coroutine: (dir, dirA, fileA) in walk order.
pub fn dir_walk(path: &str) -> Vec<(String, Vec<String>, Vec<String>)> {
    fn walker(root: &str, out: &mut Vec<(String, Vec<String>, Vec<String>)>) {
        let (dir_a, file_a) = walk_dir(root);
        out.push((root.to_string(), dir_a.clone(), file_a));
        for d in dir_a {
            walker(&path_join(&[root, &d]), out);
        }
    }
    let mut out = Vec::new();
    walker(path, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_parts_match_lua() {
        // Same answers as dirname/extname/removeExt/barefilename in tools/fileOps.lua.
        assert_eq!(dirname("/a/b/c.lua"), "/a/b/");
        assert_eq!(dirname("c.lua"), "./");
        assert_eq!(extname("/a/b.d/c.lua"), ".lua");
        assert_eq!(extname("/a/b.d/c"), "");
        assert_eq!(extname(".bashrc"), ".bashrc");
        assert_eq!(extname("a.tar.gz"), ".gz");
        assert_eq!(remove_ext("/a/b.d/c.lua"), "/a/b.d/c");
        assert_eq!(remove_ext("/a/b.d/c"), "/a/b.d/c");
        assert_eq!(barefilename("/a/b/c.lua"), "c.lua");
        assert_eq!(split_file_name("x"), ("./".into(), "x".into()));
    }

    #[test]
    fn find_and_walk() {
        assert!(find_in_path(Some("sh -c"), None).0.ends_with("/sh -c"));
        assert_eq!(find_in_path(Some("no_such_cmd_xyz"), None), ("unknown_path_for_no_such_cmd_xyz".into(), false));
        assert_eq!(find_exec_path(Some("none"), None), None);
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../rt/always");
        let w = dir_walk(root);
        assert_eq!(w[0].0, root);
        assert!(w.iter().any(|(_, _, f)| f.iter().any(|x| x == "always.tdesc")));
        assert!(is_file(&format!("{root}/always.tdesc")) && !is_file(root) && is_dir(root) && exists(root));
    }
}
