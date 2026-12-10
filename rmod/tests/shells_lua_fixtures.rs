//! Compare every shell backend with the Lua output stored by fixtures/shells/gen_fixtures.sh.
use rmod::lval::{array, LVal};
use rmod::shells::base_shell::{build, capture_output, is_valid, BaseShell, ExpandT};
use rmod::tools::cosmic;
use std::collections::BTreeMap;
use std::rc::Rc;

fn unhex(f: &str) -> Option<String> {
    let h = f.strip_prefix('x')?;
    let b: Vec<u8> = (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect();
    Some(String::from_utf8(b).unwrap())
}

#[derive(Default)]
struct Case {
    name: String,
    env: BTreeMap<String, String>,
    quar: Vec<String>,
    vars: BTreeMap<String, ExpandT>,
    last_path: String,
    echo: Vec<String>,
}

fn t(func: &str, v_type: &str, vstr: Option<LVal>) -> ExpandT {
    ExpandT { vstr, v_type: v_type.into(), func_name: func.into(), ..Default::default() }
}

/// Set the case env (HOME, old _ModuleTableNNN_ blocks, quarantine list) for the run.
fn with_env<R>(c: &Case, f: impl FnOnce() -> R) -> R {
    let mut keys: Vec<String> = c.env.keys().cloned().collect();
    keys.extend(["HOME".to_string(), "LMOD_QUARANTINE_VARS".to_string()]);
    for k in &keys {
        std::env::remove_var(k);
    }
    for (k, v) in &c.env {
        std::env::set_var(k, v);
    }
    if !c.quar.is_empty() {
        std::env::set_var("LMOD_QUARANTINE_VARS", c.quar.join(":"));
    }
    let r = f();
    for k in &keys {
        std::env::remove_var(k);
    }
    r
}

#[test]
fn backends_match_lua() {
    rmod::my_globals::init_cosmic();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/shells/out");
    let (mut checked, mut skipped) = (0, Vec::new());
    for f in std::fs::read_dir(dir).unwrap() {
        let path = f.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut c = Case::default();
        let mut sh: Option<Rc<dyn BaseShell>> = None;
        for line in text.lines() {
            let w: Vec<&str> = line.split(' ').collect();
            let s = |i: usize| unhex(w[i]);
            match w[0] {
                "case" => c = Case { name: s(1).unwrap(), ..Default::default() },
                "env" => {
                    c.env.insert(s(1).unwrap(), s(2).unwrap());
                }
                "quar" => c.quar.push(s(1).unwrap()),
                "var" => {
                    c.vars.insert(s(1).unwrap(), t("set_var", "var", s(2).map(LVal::Str)));
                }
                "path" => {
                    c.last_path = s(1).unwrap();
                    c.vars.insert(c.last_path.clone(), t("set_path", "path", s(2).map(LVal::Str)));
                }
                "prio" => {
                    c.vars.get_mut(&c.last_path).unwrap().priority_str_t.insert(s(1).unwrap(), s(2));
                }
                "ref" => {
                    c.vars.get_mut(&c.last_path).unwrap().ref_count_t.insert(s(1).unwrap(), s(2));
                }
                "alias" => {
                    c.vars.insert(s(1).unwrap(), t("set_alias", "alias", s(2).map(LVal::Str)));
                }
                "func" => {
                    let v = s(2).map(|b| LVal::Tbl(array([LVal::Str(b), LVal::Str(s(3).unwrap())])));
                    c.vars.insert(s(1).unwrap(), t("set_shell_function", "shell_function", v));
                }
                "complete" => {
                    c.vars.insert(s(1).unwrap(), t("set_complete_delay", "complete", s(2).map(LVal::Str)));
                }
                "exportfn" => {
                    let v = (w[2] == "1").then_some(LVal::Bool(true));
                    c.vars.insert(s(1).unwrap(), t("set_export_shell_function_delay", "export_shell_function", v));
                }
                "echoarg" => c.echo.push(s(1).unwrap()),
                "shell" => {
                    let b = build(&s(1).unwrap());
                    assert_eq!(b.name(), s(2).unwrap());
                    assert_eq!(b.type_(), s(3).unwrap());
                    assert_eq!(b.real_shell().to_string(), w[4]);
                    sh = Some(b);
                }
                tag => {
                    let what = format!("{} / {} / {tag}", path.display(), c.name);
                    if w[1] == "error" || s(2).unwrap_or_default().contains("table:\\ 0x") {
                        skipped.push(what);
                        continue;
                    }
                    let b = build(&sh.as_ref().unwrap().name());
                    let want = (s(1).unwrap(), s(2).unwrap());
                    let args: Vec<&str> = c.echo.iter().map(|x| x.as_str()).collect();
                    let entries: Vec<(String, ExpandT)> = c.vars.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                    let ((), o, e) = with_env(&c, || {
                        capture_output(|| match tag {
                            "expand" => b.expand_entries(&entries),
                            "echo1" => {
                                cosmic::assign("LMOD_REDIRECT", Some("yes".into()));
                                b.echo(&args)
                            }
                            "echo0" => {
                                cosmic::assign("LMOD_REDIRECT", Some("no".into()));
                                b.echo(&args)
                            }
                            "fail" => b.report_failure(),
                            _ => panic!("bad tag {tag}"),
                        })
                    });
                    assert_eq!((o, e), want, "{what}");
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
        assert_eq!(build(n).name(), want);
    }
    assert!(is_valid("R").is_some() && is_valid("BASH").is_none());
    let s = build("bash");
    s.set_active(false);
    let e = vec![("A".to_string(), t("set_var", "var", Some(LVal::Str("1".into()))))];
    let ((), o, err) = capture_output(|| s.expand_entries(&e));
    assert_eq!((o.as_str(), err.as_str()), ("", ""));
}
