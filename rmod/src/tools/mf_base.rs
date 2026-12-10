//! Port of tools/MF_Base.lua.

use std::collections::{BTreeMap, BTreeSet};

/// Env table: name -> value.
pub type EnvT = BTreeMap<String, String>;

/// convertSh2MF resultT: block name (Vars, Aliases, Funcs, Complete,
/// ExportFuncs) -> (old, new) raw text blocks.
pub type ResultT = BTreeMap<String, (String, String)>;

/// MF_Base: writer of one modulefile syntax (Lua or TCL).
pub trait MfBase {
    /// MF_Base:name()
    fn name(&self) -> &'static str;
    /// setenv(k, v) line.
    fn setenv(&self, k: &str, v: &str) -> String;
    /// prepend_path(k, v) line.
    fn prepend_path(&self, k: &str, v: &str) -> String;
    /// append_path(k, v) line.
    fn append_path(&self, k: &str, v: &str) -> String;
    /// alias(k, v) line.
    fn alias(&self, k: &str, v: &str) -> String;
    /// shell_function(k, v) line.
    fn shell_function(&self, k: &str, v: &str) -> String;
    /// MF_Base:complete(shellName, name, value): base returns nil.
    fn complete(&self, _shell_name: &str, _name: &str, _value: &str) -> Option<String> {
        None
    }
    /// export_shell_function(k) line.
    fn export_shell_function(&self, k: &str) -> String;
    /// MF_Base:header(): base returns nil.
    fn header(&self) -> Option<String> {
        None
    }

    /// MF_Base:process(shellName, ignoreT, resultT) -> modulefile lines.
    fn process(&self, _shell_name: &str, _ignore_t: &BTreeSet<String>, _result_t: &ResultT) -> Vec<String> {
        todo!("MF_Base.lua:process")
    }
    /// MF_Base:processAliases(shellName, old, new, a)
    fn process_aliases(&self, _shell_name: &str, _old: &str, _new: &str, _a: &mut Vec<String>) {
        todo!("MF_Base.lua:processAliases")
    }
    /// MF_Base:processFuncs(shellName, old, new, a)
    fn process_funcs(&self, _shell_name: &str, _old: &str, _new: &str, _a: &mut Vec<String>) {
        todo!("MF_Base.lua:processFuncs")
    }
    /// MF_Base:processComplete(shellName, old, new, a)
    fn process_complete(&self, _shell_name: &str, _old: &str, _new: &str, _a: &mut Vec<String>) {
        todo!("MF_Base.lua:processComplete")
    }
    /// MF_Base:processExportFuncs(shellName, oldEnvT, envT, a)
    fn process_export_funcs(&self, _shell_name: &str, _old_env_t: &EnvT, _env_t: &EnvT, _a: &mut Vec<String>) {
        todo!("MF_Base.lua:processExportFuncs")
    }
    /// MF_Base:processVars(ignoreT, oldEnvT, envT, a)
    fn process_vars(&self, _ignore_t: &BTreeSet<String>, _old_env_t: &EnvT, _env_t: &EnvT, _a: &mut Vec<String>) {
        todo!("MF_Base.lua:processVars")
    }
}

/// MF_Base.build(kind): "tcl" -> MF_TCL, else MF_Lua.
pub fn build(_kind: Option<&str>) -> Box<dyn MfBase> {
    todo!("MF_Base.lua:build")
}
