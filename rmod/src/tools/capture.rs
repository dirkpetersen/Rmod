//! Port of tools/capture.lua.

use crate::tools::{cosmic, dbg};
use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

/// `capture(cmd, envT)` -> (stdout, success). envT vars are set only for
/// the command (false/None value unsets). LMOD_LD_LIBRARY_PATH and
/// LMOD_LD_PRELOAD (configure time) become LD_LIBRARY_PATH / LD_PRELOAD.
/// stderr goes to ours, as with io.popen.
pub fn capture(cmd: &str, env_t: Option<&BTreeMap<String, Option<String>>>) -> (String, bool) {
    dbg::start(&["capture(", cmd, ")"]);
    let mut env: BTreeMap<String, Option<String>> = env_t.cloned().unwrap_or_default();
    for (k, v) in [("LMOD_LD_LIBRARY_PATH", "LD_LIBRARY_PATH"), ("LMOD_LD_PRELOAD", "LD_PRELOAD")] {
        if let Some(value) = cosmic::with(|c| c.get(k, Some(""))).filter(|s| !s.is_empty()) {
            env.insert(v.to_string(), Some(value));
        }
    }
    // io.popen runs execl("/bin/sh", "sh", "-c", cmd): argv[0] shows in shell errors.
    let mut c = Command::new("/bin/sh");
    c.arg0("sh").arg("-c").arg(crate::tools::bytes::os(cmd)).stdin(Stdio::inherit()).stderr(Stdio::inherit());
    for (k, v) in &env {
        match v {
            Some(v) => c.env(k, crate::tools::bytes::os(v)),
            None => c.env_remove(k),
        };
    }
    let (out, ok) = match c.output() {
        Ok(o) => (crate::tools::bytes::decode(&o.stdout), o.status.success()),
        Err(_) => (String::new(), false),
    };
    dbg::fini("capture");
    (out, ok)
}

#[cfg(test)]
mod tests {
    #[test]
    fn capture_env_and_status() {
        crate::my_globals::init_cosmic();
        let mut e = std::collections::BTreeMap::new();
        e.insert("RMOD_CAPTURE_X".to_string(), Some("42".to_string()));
        assert_eq!(super::capture("echo $RMOD_CAPTURE_X", Some(&e)), ("42\n".to_string(), true));
        assert!(!super::capture("exit 3", None).1);
    }
}
