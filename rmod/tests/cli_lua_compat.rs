//! Compare with fixtures made by the real Lua code (fixtures/cli/gen_fixtures.lua).
use rmod::lval::{LTbl, LVal};
use rmod::options::parse;
use rmod::parse_version::parse_version;

const USAGE: &str = "module [options] sub-command [args ...]";
const DESCRIPTION: &str = "This tool allow a user to control their environment by load and unloading modulefiles.  See https://lmod.readthedocs.org for more details.";

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")
}

#[test]
fn parse_version_matches_lua() {
    let cases = include_str!("fixtures/cli/version_cases.txt");
    let exp: Vec<&str> = include_str!("fixtures/cli/version_expected.txt").lines().collect();
    let mut n = 0;
    for (inp, e) in cases.lines().zip(&exp) {
        assert_eq!(format!("{}\t{}", esc(inp), esc(&parse_version(inp))), *e);
        n += 1;
    }
    assert_eq!(n, exp.len());
}

fn num(n: f64) -> String {
    if n.fract() == 0.0 { format!("{}", n as i64) } else { format!("{n}") }
}

fn dump(t: &LTbl, warn: &[String]) -> String {
    let mut out = String::new();
    for (k, v) in t {
        let k = format!("{k:?}");
        let k = k.trim_start_matches("Str(\"").trim_end_matches("\")");
        match v {
            LVal::Bool(b) => out += &format!("{k}\tbool\t{b}\n"),
            LVal::Int(n) => out += &format!("{k}\tnum\t{}\n", num(*n as f64)),
            LVal::Num(n) => out += &format!("{k}\tnum\t{}\n", num(*n)),
            LVal::Str(s) => out += &format!("{k}\tstri\t{}\n", esc(s)),
            LVal::Tbl(a) => a.values().enumerate().for_each(|(i, s)| out += &format!("{k}[{}]\tstr\t{}\n", i + 1, esc(s.as_str().unwrap()))),
        }
    }
    warn.iter().enumerate().for_each(|(i, s)| out += &format!("warn[{}]\tstr\t{}\n", i + 1, esc(s)));
    out
}

#[test]
fn options_match_lua() {
    rmod::my_globals::init_cosmic();
    let exp = include_str!("fixtures/cli/options_expected.txt");
    let blocks: Vec<&str> = exp.split("case\t").skip(1).collect();
    let cases: Vec<&str> = include_str!("fixtures/cli/options_cases.txt").lines().collect();
    assert_eq!(blocks.len(), cases.len());
    let mut bad = 0;
    for (line, block) in cases.iter().zip(&blocks) {
        let f: Vec<&str> = line.split('\t').collect();
        let args: Vec<String> = f[3..].iter().map(|s| s.to_string()).collect();
        let env = if f[2].is_empty() { None } else { Some(f[2]) };
        let (t, w) = parse("module", USAGE, DESCRIPTION, &args, env, f[1], f[0].parse().unwrap(), &|| "USAGE".to_string());
        let got = format!("{}\n{}", esc(line), dump(&t, &w));
        if got != *block {
            bad += 1;
            if bad < 4 {
                eprintln!("MISMATCH {line:?}\n--- lua\n{block}--- rust\n{got}");
            }
        }
    }
    assert_eq!(bad, 0, "{bad} of {} cases differ", cases.len());
}
