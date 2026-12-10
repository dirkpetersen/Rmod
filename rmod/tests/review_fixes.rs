//! Pre-release review findings: run `rmod lmod` in a clean env and check the result.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A temp dir with modulefiles: `files` are (relative path, content).
fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rmod_review_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (p, c) in files {
        let f = d.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, c).unwrap();
    }
    d
}

fn lmod(home: &Path, env: &[(&str, &str)], args: &[&str]) -> (String, String, i32) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rmod"));
    c.env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("RMOD_ROOT", concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .env("LMOD_TERM_WIDTH", "100")
        .args(["lmod", "bash"])
        .args(args);
    for (k, v) in env {
        c.env(k, v);
    }
    let Output { stdout, stderr, status } = c.output().unwrap();
    (String::from_utf8_lossy(&stdout).into(), String::from_utf8_lossy(&stderr).into(), status.code().unwrap_or(-1))
}

/// Finding 6: a bad `-r` pattern is an Lmod error (false + exit 1), not a Rust panic.
#[test]
fn bad_regex_pattern_is_lmod_error() {
    let d = tree("regex", &[("mf/a/1.lua", "")]);
    let mp = d.join("mf");
    for cmd in ["avail", "spider"] {
        let (out, err, rc) = lmod(&d, &[("MODULEPATH", mp.to_str().unwrap())], &["-r", cmd, "("]);
        assert_eq!(rc, 1, "{cmd}: {err}");
        assert!(out.ends_with("false\n"), "{cmd}: {out}");
        assert!(err.contains("Lmod has detected the following error: unfinished capture"), "{cmd}: {err}");
        assert!(!err.contains("panicked"), "{cmd}: {err}");
    }
}
