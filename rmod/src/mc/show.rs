//! Port of src/MC_Show.lua.

use std::{cell::RefCell, rc::Rc};

use crate::lval::{tbl_len, LKey, LTbl, LVal};
use crate::main_control::{self, MainControl, McState, MRef};
use crate::markdown_detector::is_markdown;
use crate::modfuncs::ArgT;
use crate::tools::dbg;
use crate::utils::{show_cmd_a, show_cmd_str, show_cmd_tbl, show_help_str};

/// MC_Show object. Methods not listed in the impl keep the MainControl
/// (load) meaning.
pub struct MCShow {
    state: RefCell<McState>,
}

impl MCShow {
    /// MC_Show:create() + MainControl.build setup.
    pub fn new(mode: &str) -> Self {
        MCShow { state: RefCell::new(McState::new(mode)) }
    }
}

/// `ShowResultsA[#ShowResultsA+1] = s`.
pub(crate) fn show_results_push(s: String) {
    crate::my_globals::show_results_push(&s);
}

/// An ArgT of plain values: `pack(...)` (n = values.len()).
pub(crate) fn pack(values: &[Option<LVal>]) -> ArgT {
    ArgT { pos: values.to_vec(), ..Default::default() }
}
fn s(v: &str) -> Option<LVal> {
    Some(LVal::from(v))
}

/// `A[#A+1] = ShowCmdA(name, mA)`
pub(crate) fn show_a(name: &str, m_a: &[MRef]) -> Vec<bool> {
    let copies: Vec<_> = m_a.iter().map(|m| m.borrow().clone()).collect();
    show_results_push(show_cmd_a(name, &copies));
    Vec::new()
}

/// l_ShowCmd(name, argT) for a modulefile argT: ShowCmdTbl when it was
/// called with a table, else ShowCmdStr.
fn show_cmd_argt(name: &str, a: &ArgT) {
    let is_tbl = a.get("kind").and_then(LVal::as_str) == Some("Table");
    if is_tbl {
        show_results_push(show_cmd_tbl(name, a));
    } else {
        show_results_push(show_cmd_str(name, a));
    }
}

/// l_ShowCmd(name, first_elem, ...) with plain values.
fn show_cmd_vals(name: &str, values: &[Option<LVal>]) {
    show_results_push(show_cmd_str(name, &pack(values)));
}

/// l_ShowCmd(name, ...) for message args (table form or value list).
fn show_cmd_msg(name: &str, msg: &LTbl) {
    let has_str_key = msg.keys().any(|k| matches!(k, LKey::Str(_)));
    if has_str_key {
        let n = tbl_len(msg);
        let pos = (1..=n).map(|i| msg.get(&LKey::Int(i as i64)).cloned()).collect();
        let named = msg.iter().filter(|(k, _)| !matches!(k, LKey::Int(i) if *i >= 1 && (*i as usize) <= n)).map(|(k, v)| (k.clone(), v.clone())).collect::<LTbl>();
        let mut a = ArgT { pos, named, ..Default::default() };
        a.named.insert("kind".into(), "Table".into());
        show_results_push(show_cmd_tbl(name, &a));
    } else if msg.is_empty() {
        // first_elem is an empty table -> {n = 0, kind = "Array"}
        show_cmd_vals(name, &[]);
    } else {
        let pos = (1..=tbl_len(msg)).map(|i| msg.get(&LKey::Int(i as i64)).cloned()).collect::<Vec<_>>();
        show_cmd_vals(name, &pos);
    }
}

/// `MC_Show.execute` text.
pub(crate) fn execute_str(a: &ArgT) -> String {
    let cmd = a.get("cmd").map(|v| v.to_lua_string()).unwrap_or_default();
    let modes: Vec<String> = a
        .get("modeA")
        .and_then(LVal::as_tbl)
        .map(|t| (1..=tbl_len(t)).map(|i| t[&LKey::Int(i as i64)].to_lua_string()).collect())
        .unwrap_or_default();
    format!("execute{{cmd=\"{cmd}\", modeA={{\"{}\"}}}}\n", modes.join("\", \""))
}

/// `MC_Show.set_shell_function` text.
pub(crate) fn set_shell_function_str(name: &str, bash: &str, csh: &str) -> String {
    use crate::tools::string_utils::double_quote_string;
    format!("set_shell_function(\"{name}\",{},{})\n", double_quote_string(bash), double_quote_string(csh))
}

/// `setenv_posix(name, value, true)` with value == false -> nil.
fn setenv_from_arg(a: &ArgT) {
    let name = a.str(1).unwrap_or_default();
    let value = match a.pos.get(1).cloned().flatten() {
        None | Some(LVal::Bool(false)) => None,
        Some(v) => Some(v.to_lua_string()),
    };
    crate::var::setenv_posix(&name, value.as_deref());
}

#[allow(unused_variables)]
impl MainControl for MCShow {
    fn state(&self) -> &RefCell<McState> { &self.state }
    fn name(&self) -> &'static str { "MC_Show" }
    fn mname_type(&self) -> &'static str { "load" }
    fn tcl_mode(&self) -> &'static str { "display" }
    fn setenv(&self, a: &ArgT) {
        setenv_from_arg(a);
        show_cmd_argt("setenv", a);
    }
    fn unsetenv(&self, a: &ArgT) {
        crate::var::setenv_posix(&a.str(1).unwrap_or_default(), None);
        show_cmd_argt("unsetenv", a);
    }
    fn pushenv(&self, a: &ArgT) {
        setenv_from_arg(a);
        show_cmd_argt("pushenv", a);
    }
    fn prepend_path(&self, a: &ArgT) { show_cmd_argt("prepend_path", a) }
    fn append_path(&self, a: &ArgT) { show_cmd_argt("append_path", a) }
    fn remove_path(&self, a: &ArgT) { show_cmd_argt("remove_path", a) }
    fn set_alias(&self, name: &str, value: &str) { show_cmd_vals("set_alias", &[s(name), s(value)]) }
    fn unset_alias(&self, name: &str, value: &str) { show_cmd_vals("unset_alias", &[s(name)]) }
    fn set_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        show_results_push(set_shell_function_str(name, bash_func, csh_func));
    }
    fn unset_shell_function(&self, name: &str, bash_func: &str, csh_func: &str) {
        show_cmd_vals("set_shell_function", &[s(name), s(bash_func), s(csh_func)]);
    }
    fn add_property(&self, name: &str, value: &str) { show_cmd_vals("add_property", &[s(name), s(value)]) }
    fn remove_property(&self, name: &str, value: &str) { show_cmd_vals("remove_property", &[s(name), s(value)]) }
    fn load(&self, m_a: &[MRef]) -> Vec<bool> { show_a("load", m_a) }
    fn load_usr(&self, m_a: &[MRef]) -> Vec<bool> { self.load(m_a) }
    fn load_any(&self, m_a: &[MRef]) -> Vec<bool> { show_a("load_any", m_a) }
    fn try_load(&self, m_a: &[MRef]) -> Vec<bool> { show_a("try_load", m_a) }
    fn unload(&self, m_a: &[MRef]) -> Vec<bool> { show_a("unload", m_a) }
    fn always_load(&self, m_a: &[MRef]) -> Vec<bool> { show_a("always_load", m_a) }
    fn always_unload(&self, m_a: &[MRef]) -> Vec<bool> { show_a("always_unload", m_a) }
    fn depends_on(&self, m_a: &[MRef]) -> Vec<bool> { show_a("depends_on", m_a) }
    fn depends_on_any(&self, m_a: &[MRef]) -> Vec<bool> { show_a("depends_on_any", m_a) }
    fn prereq(&self, m_a: &[MRef]) -> Vec<bool> { show_a("prereq", m_a) }
    fn prereq_any(&self, m_a: &[MRef]) -> Vec<bool> { show_a("prereq_any", m_a) }
    fn conflict(&self, m_a: &[MRef]) -> Vec<bool> { show_a("conflict", m_a) }
    fn mgrload(&self, required: bool, active: &LTbl) -> Vec<bool> {
        show_cmd_vals("mgrload", &[Some(required.into()), Some(LVal::Tbl(active.clone()))]);
        Vec::new()
    }
    fn family(&self, name: &str) { show_cmd_vals("family", &[s(name)]) }
    fn inherit(&self) {
        dbg::start(&["MC_Show:inherit()"]);
        show_cmd_vals("inherit", &[None]);
        crate::utils::s_indent(1);
        crate::hub::Hub::singleton().borrow().inherit_module();
        crate::utils::s_indent(-1);
        dbg::fini("MC_Show:inherit()");
    }
    fn whatis(&self, msg: &str) {
        if is_markdown(msg) {
            show_results_push("-- This whatis content will be processed as markdown in terminal display\n".into());
        }
        show_cmd_vals("whatis", &[s(msg)]);
    }
    fn help(&self, args: &[String]) {
        for content in args {
            if is_markdown(content) {
                show_results_push("-- This help content will be processed as markdown in terminal display\n".into());
            }
        }
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        show_results_push(show_help_str(&a));
    }
    fn extensions(&self, args: &[String]) {
        let v: Vec<Option<LVal>> = args.iter().map(|x| s(x)).collect();
        show_cmd_vals("extensions", if v.is_empty() { &[None] } else { &v });
    }
    fn source_sh(&self, shell_name: &str, script: &str) {
        show_cmd_vals("--source_sh", &[s(shell_name), s(script)]);
        main_control::source_sh(self, shell_name, script);
    }
    fn complete(&self, shell_name: &str, name: &str, args: &str) {
        show_cmd_vals("complete", &[s(shell_name), s(name), s(args)]);
    }
    fn uncomplete(&self, shell_name: &str, name: &str, args: &str) {
        show_cmd_vals("uncomplete", &[s(shell_name), s(name), s(args)]);
    }
    fn purge(&self, force: bool) {
        // shortcut: purge() and purge{force=false} both show "purge()".
        if force {
            let mut a = ArgT::default();
            a.named.insert("force".into(), true.into());
            a.named.insert("kind".into(), "Table".into());
            show_results_push(show_cmd_tbl("purge", &a));
        } else {
            show_cmd_vals("purge", &[None]);
        }
    }
    fn message(&self, msg: &LTbl) { show_cmd_msg("LmodMessage", msg) }
    fn msg_raw(&self, msg: &LTbl) { show_cmd_msg("LmodMsgRaw", msg) }
    fn report(&self, msg: &LTbl) { main_control::warning(self, msg) }
    fn execute(&self, t: &ArgT) { show_results_push(execute_str(t)) }
    fn lmod_break(&self, msg: Option<&str>) { show_cmd_vals("LmodBreak", &[msg.map(LVal::from)]) }
    fn have_dynamic_mpath(&self) {
        // Lua: A[#A+1] = ShowCmdA("haveDynamicMPATH", mA) with mA = nil (errors in Lua).
        show_a("haveDynamicMPATH", &[]);
    }
    fn export_shell_function(&self, func_name: &str) { show_cmd_vals("export_shell_function", &[s(func_name)]) }
    /// build_unload = MainControl.do_not_build_unload
    fn build_unload(&self) -> Option<Rc<dyn MainControl>> {
        main_control::do_not_build_unload(self)
    }
}

/// show_exit(value): global in MC_Show.lua, prints `os.exit(value)`.
pub fn show_exit(value: &str) {
    show_cmd_vals("os.exit", &[s(value)]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lval::array;

    #[test]
    fn execute_and_shell_function_text() {
        // Expected strings come from MC_Show.lua run under Lua 5.1.
        let mut a = ArgT::default();
        a.named.insert("cmd".into(), "echo hi".into());
        a.named.insert("modeA".into(), LVal::Tbl(array(["load".into(), "unload".into()])));
        assert_eq!(execute_str(&a), "execute{cmd=\"echo hi\", modeA={\"load\", \"unload\"}}\n");
        assert_eq!(
            set_shell_function_str("foo", "echo \"$1\"", "echo $*"),
            "set_shell_function(\"foo\",\"echo \\\"$1\\\"\",\"echo $*\")\n"
        );
    }
}
