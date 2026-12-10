//! Compare against outputs of the real Lua code, stored by fixtures/textfmt/gen_fixtures.lua.
use rmod::colorize::{colorize_args as colorize, use_color};
use rmod::pager::{build_pager, find_in_path};
use rmod::tools::banner::{banner_str, border};
use rmod::tools::beautiful_tbl::beautiful_tbl;
use rmod::tools::column_table::{column_table, column_table_2d, length, lua_len, LenFn};
use rmod::tools::term_width::{ask_system, term_width_from as term_width};

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let nl = self.0.iter().position(|&c| c == b'\n')?;
        let n: usize = std::str::from_utf8(&self.0[..nl]).unwrap().parse().unwrap();
        let s = &self.0[nl + 1..nl + 1 + n];
        self.0 = &self.0[nl + 2 + n..];
        Some(std::str::from_utf8(s).unwrap())
    }
    fn s(&mut self) -> String {
        self.next().unwrap().to_string()
    }
    fn i(&mut self) -> i64 {
        self.next().unwrap().parse().unwrap()
    }
    fn len_fn(&mut self) -> LenFn {
        if self.next().unwrap() == "len" { length } else { lua_len }
    }
    fn rows(&mut self) -> Vec<Vec<String>> {
        let n = self.i();
        (0..n).map(|_| { let c = self.i(); (0..c).map(|_| self.s()).collect() }).collect()
    }
}

fn opt(s: &str) -> Option<&str> {
    (s != "<unset>").then_some(s)
}

#[test]
fn matches_lua() {
    let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/textfmt/cases.txt")).unwrap();
    let mut f = Fields(&data);
    let (mut count, mut bad) = (0, 0);
    while let Some(kind) = f.next() {
        let (got, want, what) = match kind {
            "ct1" => {
                let (gap, width, len) = (f.i(), f.i(), f.len_fn());
                let n = f.i();
                let items: Vec<String> = (0..n).map(|_| f.s()).collect();
                (column_table(&items, gap, width, len), f.s(), format!("ct1 gap={gap} width={width} {items:?}"))
            }
            "ct2" => {
                let (gap, width, len) = (f.i(), f.i(), f.len_fn());
                let rows = f.rows();
                (column_table_2d(&rows, gap, width, len), f.s(), format!("ct2 width={width} {rows:?}"))
            }
            "bt" => {
                let (justify, column, wrapped, len) = (f.s(), f.i(), f.i() == 1, f.len_fn());
                let rows = f.rows();
                let got = beautiful_tbl(&rows, &justify, column, wrapped, len).unwrap_or("<nil>".into());
                (got, f.s(), format!("bt j={justify} col={column} wrapped={wrapped} {rows:?}"))
            }
            "banner" => {
                let (w, s) = (f.i(), f.s());
                (banner_str(w, &s), f.s(), format!("banner {w} {s:?}"))
            }
            "border" => {
                let (w, n) = (f.i(), f.i());
                (border(w, n), f.s(), format!("border {w} {n}"))
            }
            "color" => {
                let (color, italic) = (f.s(), f.i() == 1);
                let n = f.i();
                let args: Vec<String> = (0..n).map(|_| f.s()).collect();
                let a: Vec<&str> = args.iter().map(String::as_str).collect();
                (colorize(true, italic, Some(&color), &a), f.s(), format!("color {color} {args:?}"))
            }
            "length" => {
                let s = f.s();
                (length(&s).to_string(), f.s(), format!("length {s:?}"))
            }
            "termwidth" => {
                let (ltw, cols) = (f.s(), f.s());
                (term_width(opt(&ltw), opt(&cols), |w| w).to_string(), f.s(), format!("termwidth {ltw:?} {cols:?}"))
            }
            k => panic!("unknown record kind {k}"),
        };
        count += 1;
        if got != want {
            bad += 1;
            if bad <= 3 {
                eprintln!("MISMATCH {what}\n--- want\n{want}\n--- got\n{got}\n");
            }
        }
    }
    assert!(count > 900, "only {count} cases");
    assert_eq!(bad, 0, "{bad} of {count} cases differ from Lua");
}

#[test]
fn plain_colorize_and_use_color() {
    assert_eq!(colorize(false, false, Some("red"), &["a", "b"]), "ab");
    assert_eq!(colorize(true, false, None, &["a"]), "a");
    assert!(use_color("force", false) && use_color("yes", true) && !use_color("yes", false) && !use_color("no", true));
}

#[test]
fn ask_system_times_out_on_wedged_stty() {
    // rt/termWidthFallback scenario C: stty hangs, tput answers.
    let dir = std::env::temp_dir().join(format!("rmod_textfmt_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("stty"), "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::write(dir.join("tput"), "#!/bin/sh\necho 999\n").unwrap();
    std::process::Command::new("chmod").arg("+x").arg(dir.join("stty")).arg(dir.join("tput")).status().unwrap();
    let path = format!("{}:/bin:/usr/bin", dir.display());
    let t = std::time::Instant::now();
    assert_eq!(ask_system(80, true, &[("PATH".into(), path.clone())]), 999);
    assert!(t.elapsed().as_secs() < 3);
    assert_eq!(ask_system(80, false, &[("PATH".into(), path)]), 80);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pager_lookup() {
    assert_eq!(find_in_path("sh", "/nonexistent:/bin:/usr/bin").1, true);
    assert_eq!(find_in_path("no_such_pager_x", "/bin"), ("unknown_path_for_no_such_pager_x".into(), false));
    assert_eq!(build_pager("sh", "/bin", false), None);
    let p = build_pager("sh -x", "/bin", true).unwrap();
    assert!(p.ends_with("/sh -x"));
}
