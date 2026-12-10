//! Port of src/sh_to_modulefile.in.lua.

use crate::convert_sh2mf::convert_sh2mf;
use crate::lval::{LKey, LTbl, LVal};
use crate::tools::optiks::{Action, Optiks, OptiksArgs, OptiksOption};
use std::io::Write;

const VERSION: &str = "0.0";

fn usage() -> String {
    "Usage: $LMOD_DIR/sh_to_modulefile [options] bash_shell_script [script_options]".into()
}

/// my_error(...): print the message and the usage, then go on.
fn my_error(msg: &str) {
    eprint!("{msg}\n{}\n", usage());
}

pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    let (t, pargs) = options(&args);
    let get = |k: &str| t.get(&LKey::from(k));
    let s = |k: &str| get(k).and_then(LVal::as_str).map(str::to_string);
    let script = pargs.join(" ");
    // shortcut: -D (Dbg tracing) is accepted but not activated.
    // myGlobals.lua sets this for every Lmod program; the sourced shell inherits it.
    crate::tools::bytes::set_var("LC_ALL", "C");
    // shortcut: a missing --from value crashes the Lua program; here it means bash.
    let shell = s("inStyle").unwrap_or_else(|| "bash".into()).to_lowercase();
    let clean = get("cleanEnv").is_some_and(LVal::truthy);
    let (ok, msg, a) = convert_sh2mf(&shell, s("style").as_deref().unwrap_or("lua"), clean, &script);
    if !ok {
        eprintln!("{msg}");
        return 1;
    }
    let out = a.join("\n") + "\n";
    match s("outFn") {
        Some(f) => {
            if std::fs::File::create(crate::tools::bytes::path(&f)).and_then(|mut fh| fh.write_all(&crate::tools::bytes::encode(&out))).is_err() {
                eprintln!("Unable to write modulefile named: {f}");
                return 1;
            }
        }
        None => {
            let _ = std::io::stdout().write_all(&crate::tools::bytes::encode(&out));
        }
    }
    0
}

/// options(): the script's optionTbl (outFn, style, inStyle, cleanEnv, ...) and pargs.
fn options(args: &[String]) -> (LTbl, Vec<String>) {
    let mut p = Optiks::new(OptiksArgs { usage: Some(usage()), error: Some(my_error), version: Some(VERSION.into()), ..Default::default() });
    p.add_option(OptiksOption::new(&["-D"], "debug", Action::Count, Some("Program tracing written to stderr")));
    p.add_option(OptiksOption::new(&["--saveEnv"], "saveEnvFn", Action::Store, Some("Internal use only")));
    p.add_option(OptiksOption::new(&["--cleanEnv"], "cleanEnv", Action::StoreTrue, Some("Create a sterile user environment before analyzing")));
    p.add_option(OptiksOption::new(&["-o", "--output"], "outFn", Action::Store, Some("output modulefile")));
    let mut to = OptiksOption::new(&["--to"], "style", Action::Store, Some("Output style: either TCL or Lua. (default: Lua)"));
    to.default = Some("Lua".into());
    p.add_option(to);
    let mut from = OptiksOption::new(&["--from"], "inStyle", Action::Store, Some("Input style: either bash or csh. (default: bash)"));
    from.default = Some("bash".into());
    p.add_option(from);
    p.parse(args)
}
