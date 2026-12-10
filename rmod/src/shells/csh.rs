//! Port of shells/Csh.lua.

use super::base_shell::{BaseShell, ExpandT, ShellBase};

/// Csh.lua class.
pub struct Csh {
    pub base: ShellBase,
}

impl Csh {
    /// Csh:create()
    pub fn new() -> Self {
        Csh { base: ShellBase::new("csh", Some("csh")) }
    }
}


impl BaseShell for Csh {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Csh:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {
        todo!("Csh.lua:set_alias")
    }

    /// Csh:set_shell_function()
    fn set_shell_function(&self, _k: &str, _t: &ExpandT) {
        todo!("Csh.lua:set_shell_function")
    }

    /// Csh:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Csh.lua:expandVar")
    }

    /// Csh:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("Csh.lua:echo")
    }

    /// Csh:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Csh.lua:unset")
    }

    /// Csh:set_complete()
    fn set_complete(&self, _k: &str, _vstr: Option<&str>) {
        todo!("Csh.lua:set_complete")
    }

    /// Csh:real_shell()
    fn real_shell(&self) -> bool {
        true
    }

}
