//! Port of src/loadModuleFile.lua.

use crate::lval::{LTbl, LVal};
use crate::main_control::mcp;
use crate::tools::dbg;
use crate::tools::file_ops::{extname, is_file, path_join, path_regularize};
use crate::tools::i18n::msg_args;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// The argument table `t` of loadModuleFile(t).
#[derive(Debug, Clone, Default)]
pub struct LoadArgs {
    /// `file`: modulefile path (.lua or TCL).
    pub file: String,
    /// `shell`: shell name passed to tcl2lua (`-s`).
    pub shell: String,
    /// `mList`: active modules joined with ":" (tcl2lua `-l`).
    pub m_list: Option<String>,
    /// `help`: pass `-h` to tcl2lua.
    pub help: bool,
    /// `reportErr`: LmodError when the modulefile fails.
    pub report_err: bool,
    /// `forbiddenT` from mname:forbiddenT() (`forbiddenState`, `message`,
    /// `nearlymessage`, `after`). Empty = not forbidden.
    pub forbidden_t: LTbl,
}

thread_local! {
    /// s_mfileCountT
    static S_MFILE_COUNT_T: RefCell<BTreeMap<String, i64>> = const { RefCell::new(BTreeMap::new()) };
    /// Set by LmodBreak() (Lua raises `error({code="LmodBreak"})`).
    static S_LMOD_BREAK: Cell<bool> = const { Cell::new(false) };
}

/// Mark the running modulefile as stopped by LmodBreak (see modfuncs::lmod_break).
pub fn set_lmod_break() {
    S_LMOD_BREAK.with(|c| c.set(true));
}

fn get(t: &LTbl, k: &str) -> Option<LVal> {
    t.get(&k.into()).cloned()
}

fn lmod_error(kv: &[(&str, LVal)]) {
    mcp().error(&msg_args(kv));
}

/// loadModuleFile(t): evaluate a modulefile in the sandbox.
/// Returns false when the modulefile called LmodBreak().
pub fn load_module_file(t: &LoadArgs) -> bool {
    dbg::start(&["loadModuleFile(", &t.file, ")"]);
    let my_type = extname(&t.file);
    let forbidden_state = get(&t.forbidden_t, "forbiddenState").map(|v| v.to_lua_string());
    let mut user_name: Option<String> = None;
    let mc = mcp();

    if mc.mode() == "unload" && !is_file(&t.file) {
        dbg::fini("loadModuleFile");
        return true;
    }

    if forbidden_state.as_deref() == Some("forbid") {
        let mut kv = vec![("msg", LVal::from("e_Forbidden")), ("noTraceBack", LVal::Bool(true))];
        if let Some(m) = get(&t.forbidden_t, "message") {
            kv.push(("literal_msg", m));
        }
        kv.push(("fullName", mc.my_module_full_name().unwrap_or_default().into()));
        lmod_error(&kv);
    }

    if mc.mode() == "load" {
        let count = S_MFILE_COUNT_T.with(|c| {
            let mut c = c.borrow_mut();
            let n = c.entry(t.file.clone()).or_insert(0);
            *n += 1;
            *n
        });
        if count > 500 {
            lmod_error(&[
                ("msg", "e_Inf_Loop".into()),
                ("file", t.file.clone().into()),
                ("fullName", mc.my_module_full_name().unwrap_or_default().into()),
                ("count", LVal::Int(500)),
            ]);
        }
    }

    let mut whole: Option<String> = None;
    if my_type == ".lua" {
        if let Ok(w) = std::fs::read(crate::tools::bytes::path(&t.file)).map(|b| crate::tools::bytes::decode(&b)) {
            dbg::start(&["ModuleFile"]);
            dbg::print(&[&w]);
            dbg::fini("ModuleFile");
            whole = Some(w);
        }
    } else {
        dbg::print(&["Reading tcl file\n"]);
        user_name = mc.my_module_usr_name();
        let full_name = mc.my_module_full_name().unwrap_or_default();
        let mut a: Vec<String> = vec![
            "-l".into(),
            format!("\"{}\"", t.m_list.as_deref().unwrap_or("")),
            "-f".into(),
            full_name,
            "-m".into(),
            mc.tcl_mode().into(),
            "-u".into(),
            user_name.clone().unwrap_or_default(),
            "-s".into(),
            t.shell.clone(),
        ];
        if let Ok(ldlib) = crate::tools::bytes::var("LD_LIBRARY_PATH") {
            a.extend(["-L".into(), format!("\"{ldlib}\"")]);
        }
        if let Ok(ld_preload) = crate::tools::bytes::var("LD_PRELOAD") {
            a.extend(["-P".into(), format!("\"{ld_preload}\"")]);
        }
        if t.help {
            a.push("-h".into());
        }
        a.push(path_regularize(&t.file, false));
        let (w, status) = crate::utils::run_tcl_prog(&path_join(&[&crate::my_globals::cmd_dir(), "tcl2lua.tcl"]), &a.join(" "));
        if !status {
            lmod_error(&[
                ("msg", "e_Unable_2_Load".into()),
                ("name", user_name.clone().unwrap_or_default().into()),
                ("fn", t.file.clone().into()),
                ("message", "Non-zero status returned".into()),
            ]);
        }
        whole = Some(w);
    }

    // (ok, error message); a table error value (LmodBreak or a user error{...}) has no message.
    let (status, msg): (bool, Option<String>) = match whole {
        Some(mut w) => {
            if crate::hook::exists("decorate_module") {
                w = decorate(&w);
            }
            S_LMOD_BREAK.with(|c| c.set(false));
            match crate::lua::sandbox::with_lua(|lua| crate::lua::sandbox::sandbox_run(lua, &crate::tools::bytes::encode(&w))) {
                Ok(_) => (true, None),
                Err(e) => {
                    let is_tbl = matches!(e.as_lua_error(), omnilua::LuaError::Runtime(v) if v.type_name() == "table");
                    (false, (!is_tbl && !S_LMOD_BREAK.with(|c| c.get())).then(|| e.to_string()))
                }
            }
        }
        None => (false, Some("Empty or non-existent file".into())),
    };

    if !status && t.report_err {
        if let Some(m) = &msg {
            lmod_error(&[
                ("msg", "e_Unable_2_Load".into()),
                ("name", user_name.unwrap_or_default().into()),
                ("fn", t.file.clone().into()),
                ("message", m.clone().into()),
            ]);
        }
    }
    let lmod_brk = S_LMOD_BREAK.with(|c| c.replace(false));

    if forbidden_state.as_deref() == Some("nearly") {
        let after = get(&t.forbidden_t, "after");
        let mut kv = match get(&t.forbidden_t, "nearlymessage") {
            Some(m) => vec![("msg", LVal::from("w_Nearly_Forbidden_w_msg")), ("literal_msg", m)],
            None => vec![("msg", LVal::from("w_Nearly_Forbidden"))],
        };
        if let Some(a) = after {
            kv.push(("after", a));
        }
        mcp().message(&msg_args(&kv));
    }
    dbg::fini("loadModuleFile");
    !lmod_brk
}

/// The decorate_module hook: append the lines it returns to the modulefile text.
fn decorate(whole: &str) -> String {
    let mc = mcp();
    let lines = crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<Vec<String>> {
        let t = lua.create_table()?;
        for (k, v) in [("path", mc.my_file_name()), ("name", mc.my_module_name()), ("version", mc.my_module_version())] {
            if let Some(v) = v {
                t.set(k, v)?;
            }
        }
        t.set("contents", whole)?;
        let r = crate::hook::apply("decorate_module", &[omnilua::Value::Table(t)]);
        Ok(match r.first() {
            Some(omnilua::Value::Table(a)) => (1..=a.len()?).map(|i| a.get::<_, omnilua::Value>(i).ok().and_then(|v| crate::lua::bridge::to_string_opt(&v)).unwrap_or_default()).collect(),
            _ => Vec::new(),
        })
    })
    .unwrap_or_default();
    format!("{whole}\n{}", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    /// tcl2lua round trip: TCL modulefiles from rt convert to Lua that omnilua compiles.
    #[test]
    fn tcl2lua_output_compiles() {
        if !crate::tools::file_ops::find_in_path(Some("tclsh"), None).1 {
            return;
        }
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let mut n = 0;
        // Walk only rt/<test>/mf trees; dir_walk follows links, and rt/*/t1 output holds link cycles.
        let mut dirs: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
        for e in std::fs::read_dir(format!("{root}/rt")).unwrap().flatten() {
            let mf = e.path().join("mf");
            if mf.is_dir() && !mf.is_symlink() {
                dirs.extend(crate::tools::file_ops::dir_walk(&mf.to_string_lossy()));
            }
        }
        for (dir, _, files) in dirs {
            // use.own creates ~/privatemodules and prints when it is missing: not a test input
            for f in files.iter().filter(|f| !f.starts_with('.') && !f.ends_with(".lua") && f.as_str() != "use.own") {
                let mf = format!("{dir}/{f}");
                if !std::fs::read_to_string(&mf).is_ok_and(|s| s.starts_with("#%Module")) || n >= 60 {
                    continue;
                }
                let out = std::process::Command::new("tclsh")
                    .env("LMOD_VERSION", crate::version::tag())
                    .args([&format!("{root}/src/tcl2lua.tcl"), "-l", "\"\"", "-f", "x/1.0", "-m", "load", "-u", "x", "-s", "bash", &mf])
                    .output()
                    .unwrap();
                if !out.status.success() {
                    continue;
                }
                let lua_src = String::from_utf8_lossy(&out.stdout).into_owned();
                let lua = omnilua::Lua::new();
                assert!(lua.load(lua_src.as_bytes()).into_function().is_ok(), "{mf}:\n{lua_src}");
                n += 1;
            }
        }
        assert!(n > 20, "only {n} TCL modulefiles converted");
    }
}
