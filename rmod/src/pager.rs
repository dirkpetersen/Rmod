//! Port of src/pager.lua.

use crate::tools::column_table::is_space;
use crate::tools::cosmic;
use crate::tools::term_width::connected2_term;
use std::cell::RefCell;
use std::io::Write;
use std::process::{Command, Stdio};

thread_local! {
    /// `s_pager`: None = not decided yet; Some(None) = bypassPager; Some(Some(cmd)) = usePager.
    static S_PAGER: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
}

/// pager(f, ...): usePager when stderr is a terminal and LMOD_PAGER is found,
/// else bypassPager.
pub fn pager(f: &mut dyn Write, s: &str) {
    let p = S_PAGER.with(|c| {
        c.borrow_mut()
            .get_or_insert_with(|| {
                let path = std::env::var("PATH").unwrap_or_default();
                let lmod_pager = cosmic::value("LMOD_PAGER").unwrap_or_else(|| "less".into());
                build_pager(&lmod_pager, &path, connected2_term())
            })
            .clone()
    });
    match p {
        Some(cmd) => {
            let _ = page(s, Some(&cmd), &cosmic::value("LMOD_PAGER_OPTS").unwrap_or_default());
        }
        None => bypass_pager(f, s),
    }
}

/// bypassPager(f, ...): write `s` to `f`.
pub fn bypass_pager(f: &mut dyn Write, s: &str) {
    let _ = f.write_all(s.as_bytes());
}

/// usePager(f, ...): pipe `s` through the pager (output to stderr).
pub fn use_pager(_f: &mut dyn Write, s: &str) {
    let path = std::env::var("PATH").unwrap_or_default();
    let (p, _) = find_in_path(&cosmic::value("LMOD_PAGER").unwrap_or_else(|| "less".into()), &path);
    let _ = page(s, Some(&p), &cosmic::value("LMOD_PAGER_OPTS").unwrap_or_default());
}

/// fileOps.lua `findInPath(exec, path)`: (command line with full path, found).
// shortcut: own copy until tools/file_ops::find_in_path (WP7) is ported; then call that.
pub fn find_in_path(exec: &str, path: &str) -> (String, bool) {
    use std::os::unix::fs::PermissionsExt;
    let not_found = (format!("unknown_path_for_{exec}"), false);
    let exec = exec.trim_matches(is_space);
    let (cmd, tail) = exec.split_at(exec.find(' ').unwrap_or(exec.len()));
    let is_exec = |p: &str| {
        std::fs::metadata(p).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    };
    // Lua checks isDir(cmd), not isDir(fullcmd), on the PATH search; kept as is.
    let cmd_is_dir = std::path::Path::new(cmd).is_dir();
    if cmd.contains('/') {
        return if is_exec(cmd) && !cmd_is_dir { (exec.to_string(), true) } else { not_found };
    }
    for dir in path.split(':') {
        let full = if dir.is_empty() { cmd.to_string() } else { format!("{}/{cmd}", dir.trim_end_matches('/')) };
        if is_exec(&full) && !cmd_is_dir {
            return (full + tail, true);
        }
    }
    not_found
}

/// pager.lua buildPager: the pager command line to use, or None to write directly.
/// `lmod_pager` is the LMOD_PAGER value (default "less").
pub fn build_pager(lmod_pager: &str, path: &str, connected_to_term: bool) -> Option<String> {
    let (p, found) = find_in_path(lmod_pager, path);
    (connected_to_term && found).then_some(p)
}

/// pager(io.stderr, text): pipe through `LESS=<opts> <pager> 1>&2`, or write to stderr when `pager` is None.
pub fn page(text: &str, pager: Option<&str>, pager_opts: &str) -> std::io::Result<()> {
    let Some(p) = pager else {
        return std::io::stderr().write_all(text.as_bytes());
    };
    let mut child = Command::new("/bin/sh")
        .args(["-c", &format!("LESS={pager_opts} {p} 1>&2")])
        .stdin(Stdio::piped())
        .spawn()?;
    let _ = child.stdin.take().unwrap().write_all(text.as_bytes());
    child.wait().map(|_| ())
}
