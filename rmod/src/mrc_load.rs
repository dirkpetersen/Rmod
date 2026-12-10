//! Port of src/mrc_load.lua.
//! This file loads the .modulerc.lua, .modulerc and .version files.

use crate::lval::{tbl_len, LKey, LTbl, LVal};
use crate::mrc_funcs::{push_mod_a, reset_mod_a, take_mod_a};
use crate::tools::dbg;
use crate::tools::file_ops::{extname, path_join, path_regularize};
use crate::tools::i18n::msg_args;
use std::cell::RefCell;

thread_local! {
    static S_FN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// myMRC_file(): the RC file being read.
pub fn my_mrc_file() -> Option<String> {
    S_FN.with(|f| f.borrow().clone())
}

/// mrc_load(fn): run a .modulerc(.lua) file (TCL ones via RC2lua.tcl) and
/// return ModA, the list of {action = ..., ...} entries.
pub fn mrc_load(fname: &str) -> Vec<LTbl> {
    dbg::start(&["mrc_load(fn:", fname, ")"]);
    reset_mod_a();
    let s_fn = path_regularize(fname, false);
    S_FN.with(|f| *f.borrow_mut() = Some(s_fn.clone()));
    if extname(&s_fn) == ".lua" {
        let status = match std::fs::read(crate::tools::bytes::path(&s_fn)) {
            Ok(bytes) => {
                let whole = crate::tools::bytes::decode(&bytes);
                dbg::start(&["RC_File(", &s_fn, ")"]);
                dbg::print(&[&whole]);
                dbg::fini("RC_File");
                crate::mrc_sandbox::mrc_sandbox_run(&whole)
            }
            Err(_) => Err("Unreadable or Empty or non-existent file".to_string()),
        };
        if let Err(msg) = status {
            crate::main_control::mcp().warning(&msg_args(&[
                ("msg", "e_Unable_2_Load".into()),
                ("name", "<unknown>".into()),
                ("fn", s_fn.clone().into()),
                ("message", msg.into()),
            ]));
        }
    } else {
        let (whole, ok) = crate::utils::run_tcl_prog(&path_join(&[&crate::my_globals::cmd_dir(), "RC2lua.tcl"]), &s_fn);
        if !ok || load_tcl_output(&whole).is_err() {
            crate::main_control::mcp().error(&msg_args(&[("msg", "e_Unable_2_parse".into()), ("path", s_fn.clone().into())]));
        }
    }
    dbg::fini("mrc_load");
    take_mod_a()
}

/// Run the `ModA = {...}` text that RC2lua.tcl prints and append its
/// entries to ModA. Lmod runs it with `load(whole)()` in the global env;
/// it is only a table constructor, so a fresh env is the same.
// shortcut: a runtime error here is reported as e_Unable_2_parse (Lmod would crash with a Lua error).
fn load_tcl_output(whole: &str) -> Result<(), String> {
    let mod_a = crate::lua::sandbox::with_lua(|lua| -> omnilua::Result<Option<LVal>> {
        let env = lua.create_table()?;
        lua.load(&*crate::tools::bytes::encode(whole)).set_name(whole).set_environment(env.clone()).exec()?;
        let v: omnilua::Value = env.get("ModA")?;
        Ok(crate::lua::bridge::to_lval(&v))
    })
    .map_err(|e| e.to_string())?;
    if let Some(LVal::Tbl(t)) = mod_a {
        for i in 1..=tbl_len(&t) as i64 {
            if let Some(LVal::Tbl(e)) = t.get(&LKey::Int(i)) {
                push_mod_a(e.clone());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::serialize_tbl::{serialize_tbl, Opts};
    use std::process::Command;

    fn root() -> String {
        crate::my_globals::project_dir().to_string_lossy().into_owned()
    }

    fn ser(mod_a: Vec<LTbl>) -> String {
        let o = Opts { name: Some("ModA".into()), indent: Some(String::new()), ..Default::default() };
        serialize_tbl(&o, &LVal::Tbl(crate::lval::array(mod_a.into_iter().map(LVal::Tbl))))
    }

    /// ModA from real Lua 5.1 running src/mrc_funcs.lua on `file`, or None
    /// when no usable lua is on PATH.
    fn lua_mod_a(file: &str, lua_body: &str) -> Option<String> {
        let script = format!(
            r#"package.path = "{r}/src/?.lua;{r}/tools/?.lua;" .. package.path
            require("posix"); require("strict"); require("declare"); require("serializeTbl")
            function myMRC_file() return "x" end
            declare("ModA", {{}}); declare("mcp", false)
            require("mrc_funcs")
            {lua_body}
            io.write(serializeTbl{{name="ModA", indent=true, value=ModA}})"#,
            r = root()
        );
        let script = script.replace("FILE", file);
        let out = Command::new("lua").args(["-e", &script]).output().ok()?;
        assert!(out.status.success(), "lua failed: {}", String::from_utf8_lossy(&out.stderr));
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    const LUA_RC: &[&str] = &[
        "rt/modulerc/lmodrc_797.lua",
        "rt/modulerc/mfH/Core/Bar/.modulerc.lua",
        "rt/modulerc/mfD/Core/hard/.modulerc.lua",
        "rt/modulerc/mfD/Core/cluster/.modulerc.lua",
        "rt/hidden/mf3/C/.modulerc.lua",
        "rt/modulerc/mf6/java/.modulerc.lua",
        "rt/nvv/mf5/A/.modulerc.lua",
    ];

    #[test]
    fn lua_modulerc_matches_lua51() {
        for f in LUA_RC {
            let path = format!("{}/{f}", root());
            let code = std::fs::read_to_string(&path).unwrap();
            reset_mod_a();
            crate::mrc_sandbox::mrc_sandbox_run(&code).unwrap_or_else(|e| panic!("{f}: {e}"));
            let got = ser(take_mod_a());
            let body = "setfenv(assert(loadfile(\"FILE\")), _G)()";
            let Some(want) = lua_mod_a(&path, body) else { return };
            assert_eq!(got, want, "{f}");
        }
    }

    #[test]
    fn tcl_modulerc_matches_lua51() {
        for f in ["rt/modulerc/modrc_797", "rt/modulerc/mfH/Core/BB/.modulerc", "rt/hidden/mf3/B/.modulerc", "rt/tclmodules/mf/hide/.modulerc", "rt/nvv/mf2/icr/.version"] {
            let path = format!("{}/{f}", root());
            let Ok(out) = Command::new("tclsh").arg(format!("{}/src/RC2lua.tcl", root())).arg(&path).env("LMOD_VERSION", "9.5.1").output() else { return };
            let whole = crate::tools::bytes::decode(&out.stdout);
            reset_mod_a();
            load_tcl_output(&whole).unwrap();
            let got = ser(take_mod_a());
            let body = format!("assert(loadstring([==[{whole}]==]))()");
            let Some(want) = lua_mod_a(&path, &body) else { return };
            assert_eq!(got, want, "{f}");
        }
    }

    #[test]
    fn sandbox_error_and_bad_key() {
        reset_mod_a();
        let e = crate::mrc_sandbox::mrc_sandbox_run("hide_version('a/1')\nfoo()").unwrap_err();
        assert!(e.contains("[string \"hide_version('a/1')...\"]:2:"), "{e}");
        assert_eq!(take_mod_a().len(), 1);
        // os.remove is not in the sandbox
        assert!(crate::mrc_sandbox::mrc_sandbox_run("os.remove('x')").is_err());
    }
}
