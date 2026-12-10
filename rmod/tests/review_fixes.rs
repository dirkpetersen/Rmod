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

/// Finding 11: Lua's MC_Spider:setenv raises for setenv("X", true) before the mcp
/// stack pop, so mcp stays MC_Spider after the cache build and the exact-match
/// load failure is a warning (exit 0), not an error.
#[test]
fn spider_setenv_bool_leaves_mcp_spider() {
    let d = tree("exact", &[("mf/a/1.0.lua", "setenv(\"X\", true)\n"), ("mf/b/1.0.lua", "setenv(\"B\",\"1\")\n")]);
    let mp = d.join("mf");
    let (out, err, rc) = lmod(&d, &[("MODULEPATH", mp.to_str().unwrap()), ("LMOD_EXACT_MATCH", "yes")], &["load", "b"]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.starts_with("Lmod Warning: These module(s) or extension(s) exist but cannot be loaded as requested: \"b\""), "{err}");
    assert!(!out.contains("false"), "{out}");
}

/// Finding 14: the setenv error ends the modulefile, so a later extensions("a")
/// is not seen: spider lists only a/1.
#[test]
fn spider_stops_at_setenv_bool() {
    let d = tree("ext", &[("mf/x/1.0.lua", "setenv(\"X\", true) extensions(\"a\")\n"), ("mf/y/1.0.lua", "extensions(\"a/1\")\n")]);
    let mp = d.join("mf");
    let (_, err, rc) = lmod(&d, &[("MODULEPATH", mp.to_str().unwrap())], &["spider"]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("  a: a/1 (E)\n"), "{err}");
}

/// Finding 9: a SitePackage.lua syntax error names file:line; a bad LMOD_RC or
/// LMOD_SITE_MSG_FILE stops Lmod (exit 1, no shell output) as in Lua.
#[test]
fn bad_site_rc_and_msg_files_stop() {
    let d = tree("site", &[
        ("mf/a/1.lua", ""),
        ("site/SitePackage.lua", "local a = b:c\n"),
        ("rc.lua", "scDescriptT = 5; propT = \"x\"\n"),
        ("msg.lua", "x = 1\n"),
    ]);
    let mp = d.join("mf");
    let mp = mp.to_str().unwrap();
    let p = |f: &str| d.join(f).to_str().unwrap().to_string();
    let (out, err, rc) = lmod(&d, &[("MODULEPATH", mp), ("LMOD_PACKAGE_PATH", &p("site"))], &["list"]);
    assert!(rc == 1 && out.is_empty(), "{rc} {out}");
    assert!(err.contains("SitePackage.lua:2: function arguments expected near <eof>"), "{err}");
    let (out, err, rc) = lmod(&d, &[("MODULEPATH", mp), ("LMOD_RC", &p("rc.lua"))], &["avail"]);
    assert!(rc == 1 && out.is_empty(), "{rc} {out}");
    assert!(err.contains("rc.lua: ") && err.contains("table expected, got string"), "{err}");
    let (out, err, rc) = lmod(&d, &[("MODULEPATH", mp), ("LMOD_SITE_MSG_FILE", &p("msg.lua"))], &["avail"]);
    assert!(rc == 1 && out.is_empty(), "{rc} {out}");
    assert!(err.contains("msg.lua: bad argument #1 to 'pairs' (table expected, got nil)"), "{err}");
}

/// Finding 7: computeHashSum makes its temp file like os.tmpname (O_EXCL), quotes
/// its path for the shell, and removes it.
#[test]
fn compute_hash_sum_temp_file() {
    let d = tree("hash", &[("mf/a/1.lua", "setenv(\"A\",\"1\")\n")]);
    let tmp = d.join("t d'x");
    std::fs::create_dir_all(&tmp).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_rmod"))
        .env("TMPDIR", &tmp)
        .env("RMOD_ROOT", concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .args(["computeHashSum", "--fullName", "a/1", "--sn", "a"])
        .arg(d.join("mf/a/1.lua"))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success() && out.trim().len() >= 32 && out.trim().bytes().all(|b| b.is_ascii_hexdigit()), "{out:?} {o:?}");
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);
}
