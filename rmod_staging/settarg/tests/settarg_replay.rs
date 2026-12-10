//! Replays the settarg calls of rt/settarg/settarg.tdesc (see tests/replay.sh)
//! and compares stdout/stderr with the output of the Lua original.

#[test]
fn replay_matches_lua_settarg() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let out = std::env::temp_dir().join(format!("rmod_settarg_replay_{}.txt", std::process::id()));
    let st = std::process::Command::new("bash")
        .arg(format!("{dir}/tests/replay.sh"))
        .arg(&out)
        .arg(env!("CARGO_BIN_EXE_rmod_settarg"))
        .status()
        .expect("run tests/replay.sh");
    assert!(st.success());
    let got = std::fs::read_to_string(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    let want = std::fs::read_to_string(format!("{dir}/tests/fixtures/expected.txt")).unwrap();
    if got != want {
        let line = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(0);
        panic!("first difference at line {}:\n got: {:?}\nwant: {:?}", line + 1, got.lines().nth(line), want.lines().nth(line));
    }
}
