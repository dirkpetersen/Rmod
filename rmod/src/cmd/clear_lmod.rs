//! Port of src/clearLMOD_cmd.in.lua.

use crate::cmd::addto::{flag, getenv};
use crate::lval::{LKey, LVal};
use crate::tools::optiks::{Action, Optiks, OptiksArgs, OptiksOption};

pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    let mut p = Optiks::new(OptiksArgs { usage: Some("Usage: ".into()), version: Some("1.0".into()), ..Default::default() });
    p.add_option(OptiksOption::new(&["-q", "--quiet"], "quiet", Action::StoreTrue, None));
    p.add_option(OptiksOption::new(&["--simple"], "simple", Action::StoreTrue, None));
    p.add_option(OptiksOption::new(&["--full"], "full", Action::StoreTrue, None));
    let mut sh = OptiksOption::new(&["-s", "--shell"], "shell", Action::Store, None);
    sh.default = Some("bash".into());
    p.add_option(sh);
    let (t, _) = p.parse(&args);
    let shell = t.get(&LKey::from("shell")).and_then(LVal::as_str).unwrap_or("bash").to_string();
    let shell = shell.as_str();
    let mut o = String::new();
    // The original only ever sets values to "", so only the unset branches are reachable.
    let unsetenv = |n: &str| match shell {
        "csh" => format!("unsetenv {n};\n"),
        "python" => format!("os.environ['{n}'] = ''\ndel os.environ['{n}']\n"),
        _ => format!("unset {n};\n"),
    };
    for n in ["_ModuleTable_Sz_", "LOADEDMODULES", "_LMFILES_"] {
        o += &unsetenv(n);
    }
    let keys: Vec<String> = std::env::vars_os().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
    if !flag(&t, "full") {
        for k in 1.. {
            let n = format!("_ModuleTable{k:03}_");
            if getenv(&n).is_none() {
                break;
            }
            o += &unsetenv(&n);
        }
        for k in keys.iter().filter(|k| k.starts_with("__LMOD_REF_COUNT_")) {
            o += &unsetenv(k);
        }
        print!("{o}");
        return 0;
    }
    if !flag(&t, "quiet") {
        eprint!("Executing a module purge and removing all Lmod environment variables, aliases and shell functions\n");
        eprint!("This includes the module and ml commands!\n");
    }
    for n in [
        "SETTARG_TAG1", "SETTARG_TAG2", "MODULESHOME", "MODULEPATH", "MODULEPATH_ROOT",
        "LMOD_MODULERCFILE", "LMOD_MODULERC", "MODULERCFILE", "TARG_TITLE_BAR_PAREN",
        "__Init_Default_Modules",
    ] {
        o += &unsetenv(n);
    }
    for n in ["module", "ml", "clearMT", "clearLmod", "xSetTitleLmod"] {
        match shell {
            "csh" => o += &format!("unalias {n};\n"),
            "python" => {}
            _ => o += &format!("unset -f {n} 2> /dev/null || true;\n"),
        }
    }
    let is_mt = |k: &str| {
        // Lua pattern ^_ModuleTable%d%d+_
        k.strip_prefix("_ModuleTable").is_some_and(|r| {
            let d = r.bytes().take_while(u8::is_ascii_digit).count();
            d >= 2 && r.as_bytes().get(d) == Some(&b'_')
        })
    };
    for k in keys.iter().filter(|k| k.starts_with("LMOD") || is_mt(k)) {
        o += &unsetenv(k);
    }
    print!("{o}");
    0
}
