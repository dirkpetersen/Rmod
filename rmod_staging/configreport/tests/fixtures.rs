//! Compare with the real Lua Lmod output. Regenerate with tests/data/gen.sh.
#![allow(non_snake_case)]
use rmod_configreport::*;
use std::fs;

fn s(x: &str) -> Val {
    Val::Str(x.into())
}

fn read(case: &str, f: &str) -> String {
    fs::read_to_string(format!("{}/tests/data/{case}/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// Drop the `version()` banner that lmod.in.lua writes before the report.
fn strip_banner(out: &str) -> &str {
    let m = "    https://lmod.readthedocs.io\n\n";
    &out[out.find(m).expect("banner") + m.len()..]
}

fn check(case: &str, inp: ConfigInput) {
    assert_eq!(strip_banner(&read(case, "config.txt")), report(&inp, false), "--config {case}");
    assert_eq!(strip_banner(&read(case, "mini.txt")), report(&inp, true), "--miniConfig {case}");
    let js = report_json(&inp);
    assert_eq!(read(case, "json_sorted.txt"), js, "--config_json {case}");
    // Lua emits keys in hash order: same bytes, other order, plus "\n".
    let (mut a, mut b) = (read(case, "json.txt").into_bytes(), (js + "\n").into_bytes());
    a.sort();
    b.sort();
    assert!(a == b, "--config_json raw {case}");
}

macro_rules! case {
    ($($n:ident),*) => {$(
        #[test]
        fn $n() {
            check(stringify!($n), include!(concat!("data/", stringify!($n), "/input.rs")));
        }
    )*};
}

case!(default, help, configDir, sitePkg, vars);
