//! Port of proj_mgmt/testFileOps.lua: prints what tools/fileOps.lua
//! isFile/exists/isDir return (here: tools/file_ops.rs).

use crate::tools::file_ops::{exists, is_dir, is_file};

/// Lua `tostring(isFile(fn))` / `tostring(exists(fn))`: for a symlink Lua
/// returns `realpath(fn)` (a path string, or nil), not a boolean.
fn lua_str(f: fn(&str) -> bool, p: &str) -> String {
    match std::fs::symlink_metadata(crate::tools::bytes::path(p)) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(crate::tools::bytes::path(p))
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "nil".into()),
        _ => f(p).to_string(),
    }
}

pub fn main(args: Vec<String>) -> i32 {
    let a = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    let (my_file, no_file, my_dir, my_link, my_lnk_dir) = (a(0), a(1), a(2), a(3), a(4));
    let lines = [
        ("isFile(myFile):   ", lua_str(is_file, my_file)),
        ("isFile(noFile):   ", lua_str(is_file, no_file)),
        ("isFile(myDir):    ", lua_str(is_file, my_dir)),
        ("isFile(myLnkDir): ", lua_str(is_file, my_lnk_dir)),
        // Lua: not (not isFile(myLink))
        ("isFile(myLink):   ", is_file(my_link).to_string()),
        ("exists(myFile):   ", lua_str(exists, my_file)),
        ("exists(noFile):   ", lua_str(exists, no_file)),
        ("exists(myDir):    ", lua_str(exists, my_dir)),
        ("isDir(myDir):     ", is_dir(my_dir).to_string()),
        ("isDir(myFile):    ", is_dir(my_file).to_string()),
        ("isDir(myLink):    ", is_dir(my_link).to_string()),
        ("isDir(noFile):    ", is_dir(no_file).to_string()),
        ("isDir(myLnkDir):  ", is_dir(my_lnk_dir).to_string()),
    ];
    for (k, v) in lines {
        eprintln!("{k}{v}");
    }
    0
}
