//! Port of settarg/BaseShell.lua, settarg/Bare.lua, settarg/Bash.lua, settarg/Csh.lua.

use std::collections::BTreeMap;

/// Settarg output shell (separate from shells::base_shell: only env vars).
pub trait SettargShell {
    /// BaseShell:name()
    fn name(&self) -> &'static str;
    /// <Shell>:expandVar(k, v): None or "" unsets.
    fn expand_var(&self, k: &str, v: Option<&str>);
    /// <Shell>:unset(k)
    fn unset(&self, k: &str);
    /// BaseShell:expand(tbl): _SettargTable_ goes to expand_stt.
    fn expand(&self, _tbl: &BTreeMap<String, Option<String>>) {
        todo!("settarg/BaseShell.lua:expand")
    }
    /// BaseShell:expandSTT(vstr): base64 blocks _SettargTableNNN_.
    fn expand_stt(&self, _vstr: &str) {
        todo!("settarg/BaseShell.lua:expandSTT")
    }
    /// BaseShell:getMT(): decoded _ModuleTable_ from env.
    fn get_mt(&self) -> Option<String> {
        todo!("settarg/BaseShell.lua:getMT")
    }
}

/// BaseShell.build(shell_name): sh/bash/zsh, csh/tcsh, else Bare.
pub fn build(_shell_name: &str) -> Box<dyn SettargShell> {
    todo!("settarg/BaseShell.lua:build")
}

/// settarg/Bare.lua
pub struct Bare;
impl SettargShell for Bare {
    fn name(&self) -> &'static str {
        "bare"
    }
    fn expand_var(&self, _k: &str, _v: Option<&str>) {
        unreachable!("Bare overrides expand")
    }
    fn unset(&self, _k: &str) {
        unreachable!("Bare overrides expand")
    }
    /// Bare:expand(): BeautifulTbl of k "v" to stdout.
    fn expand(&self, _tbl: &BTreeMap<String, Option<String>>) {
        todo!("settarg/Bare.lua:expand")
    }
}

/// settarg/Bash.lua
pub struct Bash;
impl SettargShell for Bash {
    fn name(&self) -> &'static str {
        "bash"
    }
    fn expand_var(&self, _k: &str, _v: Option<&str>) {
        todo!("settarg/Bash.lua:expandVar")
    }
    fn unset(&self, _k: &str) {
        todo!("settarg/Bash.lua:unset")
    }
}

/// settarg/Csh.lua
pub struct Csh;
impl SettargShell for Csh {
    fn name(&self) -> &'static str {
        "csh"
    }
    fn expand_var(&self, _k: &str, _v: Option<&str>) {
        todo!("settarg/Csh.lua:expandVar")
    }
    fn unset(&self, _k: &str) {
        todo!("settarg/Csh.lua:unset")
    }
}
