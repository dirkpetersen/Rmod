//! Compare with fixtures made by the real Lua code (tests/gen_fixtures.lua).
use rmod_cli::*;

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")
}

#[test]
fn parse_version_matches_lua() {
    let cases = include_str!("fixtures/version_cases.txt");
    let exp: Vec<&str> = include_str!("fixtures/version_expected.txt").lines().collect();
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

fn dump(t: &MasterTbl, warn: &[String]) -> String {
    let mut names: Vec<&str> = MasterTbl::NAMES.to_vec();
    names.sort();
    let mut out = String::new();
    for k in names {
        match t.get(k) {
            Val::Nil => {}
            Val::Bool(b) => out += &format!("{k}\tbool\t{b}\n"),
            Val::Num(n) => out += &format!("{k}\tnum\t{}\n", num(n)),
            Val::Str(s) => out += &format!("{k}\tstri\t{}\n", esc(&s)),
            Val::List(a) => a.iter().enumerate().for_each(|(i, s)| out += &format!("{k}[{}]\tstr\t{}\n", i + 1, esc(s))),
        }
    }
    warn.iter().enumerate().for_each(|(i, s)| out += &format!("warn[{}]\tstr\t{}\n", i + 1, esc(s)));
    out
}

#[test]
fn options_match_lua() {
    let exp = include_str!("fixtures/options_expected.txt");
    let blocks: Vec<&str> = exp.split("case\t").skip(1).collect();
    let cases: Vec<&str> = include_str!("fixtures/options_cases.txt").lines().collect();
    assert_eq!(blocks.len(), cases.len());
    let mut bad = 0;
    for (line, block) in cases.iter().zip(&blocks) {
        let f: Vec<&str> = line.split('\t').collect();
        let args: Vec<String> = f[3..].iter().map(|s| s.to_string()).collect();
        let env = if f[2].is_empty() { None } else { Some(f[2]) };
        let (t, w) = parse(&args, env, f[1], f[0].parse().unwrap(), &|| "USAGE".to_string());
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
