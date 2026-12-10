//! Replays the rt/sh_to_mf, rt/ksh_to_mf and rt/zsh_to_mf calls (tests/replay.sh)
//! with the Rust binary and compares with the Lua output in tests/fixtures
//! (regenerate with tests/gen_fixtures.sh).
use std::path::Path;
use std::process::Command;

#[test]
fn replay_matches_lua_fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("replay");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let st = Command::new("env")
        .args(["-i", "/bin/bash"])
        .arg(root.join("tests/replay.sh"))
        .arg(&out)
        .arg(env!("CARGO_BIN_EXE_sh_to_modulefile"))
        .status()
        .unwrap();
    assert!(st.success());
    for f in ["out.txt", "err.txt"] {
        let want = std::fs::read_to_string(root.join("tests/fixtures").join(f)).unwrap();
        let got = std::fs::read_to_string(out.join(f)).unwrap();
        assert_eq!(got, want, "{f} differs from the Lua fixture");
    }
}

#[test]
fn api_returns_commands() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rt/sh_to_mf/second.sh");
    let a = rmod_sh2mf::convert_sh2mf("bash", "lua", false, script).unwrap();
    assert_eq!(a, vec![r#"setenv("SECOND","FOO_BAR")"#.to_string()]);
    let e = rmod_sh2mf::convert_sh2mf("bash", "lua", false, "/no/such/file.sh").unwrap_err();
    assert!(e.starts_with("Error found in sourcing script \"/no/such/file.sh\": "));
}
