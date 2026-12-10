//! Compare the Rust ports with fixtures recorded from the Lua originals.
//! Cases: tests/fixtures/smalltools/cases.tsv, one per line, tab separated:
//!   [flag]tool  ENV=VAL ...  --  arg ...
//! flag "!" = compare exit code only (the Lua original crashes there), "~" = sort stdout lines
//! (env iteration order differs between Lua and Rust), "^" = skip stderr (Dbg trace not ported).
//! Regenerate expected.txt: `cargo test -- --ignored regen` (needs `lua` with posix/lfs on PATH).

use std::path::PathBuf;
use std::process::{Command, Output};

struct Case {
    flag: char,
    tool: String,
    env: Vec<(String, String)>,
    args: Vec<String>,
}

fn dir(p: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(p)
}

fn cases() -> Vec<Case> {
    let s = std::fs::read_to_string(dir("tests/fixtures/smalltools/cases.tsv")).unwrap();
    s.lines()
        .map(|l| {
            let mut f = l.split('\t');
            let t = f.next().unwrap();
            let flag = t.chars().next().filter(|c| "!~^".contains(*c)).unwrap_or(' ');
            let tool = t.trim_start_matches(['!', '~', '^']).to_string();
            let mut env = Vec::new();
            for e in f.by_ref() {
                if e == "--" {
                    break;
                }
                let (k, v) = e.split_once('=').unwrap();
                env.push((k.to_string(), v.to_string()));
            }
            Case { flag, tool, env, args: f.map(String::from).collect() }
        })
        .collect()
}

/// Run in a fixed cwd that holds a directory "2" (addto --exist tests the index as a path).
fn run(mut cmd: Command, c: &Case) -> Output {
    let cwd = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("smalltools_cwd");
    std::fs::create_dir_all(cwd.join("2")).unwrap();
    cmd.env_clear().current_dir(cwd);
    for k in ["PATH", "HOME", "LUA_PATH", "LUA_CPATH"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    cmd.envs(c.env.iter().map(|(k, v)| (k, v))).args(&c.args).output().unwrap()
}

fn record(c: &Case, o: &Output) -> String {
    let code = o.status.code().unwrap_or(-1);
    if c.flag == '!' {
        return format!("rc {code}\n");
    }
    let mut out = String::from_utf8_lossy(&o.stdout).into_owned();
    if c.flag == '~' {
        let mut l: Vec<&str> = out.lines().collect();
        l.sort();
        out = l.join("\n");
    }
    let err = if c.flag == '^' { String::new() } else { String::from_utf8_lossy(&o.stderr).into_owned() };
    format!("rc {code}\n--out--\n{out}\n--err--\n{err}\n")
}

fn split_expected() -> Vec<String> {
    let s = std::fs::read_to_string(dir("tests/fixtures/smalltools/expected.txt")).unwrap();
    s.split("\n=====\n").map(String::from).collect()
}

#[test]
fn rust_matches_lua_fixtures() {
    let exp = split_expected();
    let cs = cases();
    assert_eq!(exp.len(), cs.len(), "expected.txt is stale, regenerate it");
    let mut bad = 0;
    for (c, e) in cs.iter().zip(&exp) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rmod"));
        cmd.arg(if c.tool == "ml_cmd" { "ml" } else { &c.tool });
        let got = record(c, &run(cmd, c));
        if &got != e {
            bad += 1;
            eprintln!("MISMATCH {} {:?} {:?}\n--- lua:\n{e}\n--- rust:\n{got}", c.tool, c.env, c.args);
        }
    }
    assert_eq!(bad, 0, "{bad} of {} cases differ", cs.len());
}

#[test]
fn epoch_matches_lua_format() {
    let o = Command::new(env!("CARGO_BIN_EXE_rmod")).arg("epoch").output().unwrap();
    let s = String::from_utf8(o.stdout).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let v: f64 = s.trim().parse().unwrap();
    assert!((v - now).abs() < 5.0 && s.ends_with('\n') && s.len() <= 16, "{s:?}");
}

#[test]
#[ignore]
fn regen() {
    let root = std::env::var("LMOD_SRC").map(PathBuf::from).unwrap_or_else(|_| dir(".."));
    let recs: Vec<String> = cases()
        .iter()
        .map(|c| {
            let f = match c.tool.as_str() {
                "epoch" => "proj_mgmt/epoch.in.lua".to_string(),
                t => format!("src/{t}.in.lua"),
            };
            let mut cmd = Command::new("lua");
            cmd.arg(root.join(f).canonicalize().unwrap());
            record(c, &run(cmd, c))
        })
        .collect();
    std::fs::write(dir("tests/fixtures/smalltools/expected.txt"), recs.join("\n=====\n")).unwrap();
}
