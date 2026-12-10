//! Compare every backend with the Lua output stored by gen_fixtures.sh.
use rmod_shells::*;
use std::collections::{BTreeMap, HashMap, HashSet};

fn unhex(f: &str) -> Option<String> {
    let h = f.strip_prefix('x')?;
    let b: Vec<u8> = (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect();
    Some(String::from_utf8(b).unwrap())
}

#[derive(Default)]
struct Case {
    name: String,
    env: HashMap<String, String>,
    quar: HashSet<String>,
    vars: VarT,
    last_path: String,
    echo: Vec<String>,
}

fn path_entry<'a>(c: &'a mut Case) -> (&'a mut Vec<(String, Option<String>)>, &'a mut Vec<(String, Option<String>)>) {
    match c.vars.get_mut(&c.last_path) {
        Some(Entry::Path { priority, ref_count, .. }) => (priority, ref_count),
        _ => panic!("prio/ref without path"),
    }
}

#[test]
fn backends_match_lua() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let (mut checked, mut skipped) = (0, Vec::new());
    for f in std::fs::read_dir(dir).unwrap() {
        let path = f.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut c = Case::default();
        let mut sh: Option<Box<dyn Shell>> = None;
        for line in text.lines() {
            let w: Vec<&str> = line.split(' ').collect();
            let s = |i: usize| unhex(w[i]);
            match w[0] {
                "case" => { c = Case { name: s(1).unwrap(), ..Default::default() }; }
                "env" => { c.env.insert(s(1).unwrap(), s(2).unwrap()); }
                "quar" => { c.quar.insert(s(1).unwrap()); }
                "var" => { c.vars.insert(s(1).unwrap(), Entry::Var(s(2))); }
                "path" => {
                    c.last_path = s(1).unwrap();
                    c.vars.insert(c.last_path.clone(), Entry::Path { value: s(2), priority: vec![], ref_count: vec![] });
                }
                "prio" => { let e = (s(1).unwrap(), s(2)); path_entry(&mut c).0.push(e); }
                "ref" => { let e = (s(1).unwrap(), s(2)); path_entry(&mut c).1.push(e); }
                "alias" => { c.vars.insert(s(1).unwrap(), Entry::Alias(s(2))); }
                "func" => { c.vars.insert(s(1).unwrap(), Entry::ShellFunction(s(2).map(|b| (b, s(3).unwrap())))); }
                "complete" => { c.vars.insert(s(1).unwrap(), Entry::Complete(s(2))); }
                "exportfn" => { c.vars.insert(s(1).unwrap(), Entry::ExportShellFunction(w[2] == "1")); }
                "echoarg" => c.echo.push(s(1).unwrap()),
                "shell" => {
                    let b = shell_for(&s(1).unwrap());
                    assert_eq!(b.name(), s(2).unwrap());
                    assert_eq!(b.shell_type(), s(3).unwrap());
                    assert_eq!(b.real_shell().to_string(), w[4]);
                    sh = Some(b);
                }
                tag => {
                    let b = sh.as_ref().unwrap();
                    let what = format!("{} / {} / {tag}", path.display(), c.name);
                    if w[1] == "error" || s(2).unwrap_or_default().contains("table:\\ 0x") {
                        skipped.push(what);
                        continue;
                    }
                    let want = Out { stdout: s(1).unwrap(), stderr: s(2).unwrap() };
                    let args: Vec<&str> = c.echo.iter().map(|x| x.as_str()).collect();
                    let got = match tag {
                        "expand" => b.expand(&c.vars, &|k| c.env.get(k).cloned(), &|k| c.quar.contains(k)),
                        "echo1" => b.echo(&args, true),
                        "echo0" => b.echo(&args, false),
                        "fail" => Out { stdout: b.report_failure(), stderr: String::new() },
                        _ => panic!("bad tag {tag}"),
                    };
                    assert_eq!(got, want, "{what}");
                    checked += 1;
                }
            }
        }
    }
    eprintln!("checked {checked}, skipped (Lua error or table address): {skipped:#?}");
    assert!(checked > 500);
}

#[test]
fn names_and_aliases() {
    for (n, want) in [("sh", "sh"), ("ksh93", "ksh"), ("mksh", "ksh"), ("pdksh", "ksh"), ("zsh", "zsh"),
                      ("tcsh", "tcsh"), ("emacs", "lisp"), ("R", "r"), ("BASH", "bash"), ("nope", "bare")] {
        assert_eq!(shell_for(n).name(), want);
    }
    assert!(is_valid("R") && !is_valid("BASH"));
    assert_eq!(dynamic_shell("zsh"), ("zsh".to_string(), true));
    assert!(!dynamic_shell("nope").1);
    let mut s = shell_for("bash");
    s.set_active(false);
    let mut v = BTreeMap::new();
    v.insert("A".to_string(), Entry::Var(Some("1".into())));
    assert_eq!(s.expand(&v, &|_| None, &|_| false), Out::default());
}
