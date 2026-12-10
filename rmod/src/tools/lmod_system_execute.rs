//! Port of tools/lmod_system_execute.lua.

use crate::tools::{cosmic, dbg};
use crate::var::setenv_posix;

/// `lmod_system_execute(cmd)`: run cmd with LD_LIBRARY_PATH/LD_PRELOAD from
/// LMOD_LD_LIBRARY_PATH/LMOD_LD_PRELOAD, then restore them.
pub fn lmod_system_execute(cmd: &str) {
    dbg::start(&["lmod_system_execute(", cmd, ")"]);
    let mut new_t: Vec<(&str, String)> = Vec::new();
    for (k, c) in [("LD_LIBRARY_PATH", "LMOD_LD_LIBRARY_PATH"), ("LD_PRELOAD", "LMOD_LD_PRELOAD")] {
        // Lua only restores vars that were set before (newT[k] = nil is skipped).
        if let Ok(old) = crate::tools::bytes::var(k) {
            new_t.push((k, old));
        }
        setenv_posix(k, Some(&cosmic::value(c).unwrap_or_default()));
    }
    let _ = std::process::Command::new("/bin/sh").arg("-c").arg(cmd).status();
    for (k, v) in new_t {
        setenv_posix(k, Some(&v));
    }
    dbg::fini("lmod_system_execute");
}

#[cfg(test)]
mod tests {
    #[test]
    fn runs_and_restores() {
        crate::my_globals::init_cosmic();
        crate::tools::bytes::set_var("LD_PRELOAD", "");
        let out = std::env::temp_dir().join(format!("rmod_lse_{}.txt", std::process::id()));
        super::lmod_system_execute(&format!("echo \"[$LD_LIBRARY_PATH]\" > {}", out.display()));
        let want = crate::tools::cosmic::value("LMOD_LD_LIBRARY_PATH").unwrap_or_default();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), format!("[{want}]\n"));
        let _ = std::fs::remove_file(out);
        assert_eq!(crate::tools::bytes::var("LD_PRELOAD").as_deref(), Ok(""));
    }
}
