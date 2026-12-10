//! Port of shells/Bash.lua.

use super::base_shell::{BaseShell, ExpandT, ShellBase};

/// Bash.lua class.
pub struct Bash {
    pub base: ShellBase,
}

impl Bash {
    /// Bash:create()
    pub fn new() -> Self {
        Bash { base: ShellBase::new("bash", Some("sh")) }
    }
}


impl BaseShell for Bash {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Bash:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {
        todo!("Bash.lua:set_alias")
    }

    /// Bash:set_shell_function()
    fn set_shell_function(&self, _k: &str, _t: &ExpandT) {
        todo!("Bash.lua:set_shell_function")
    }

    /// Bash:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Bash.lua:expandVar")
    }

    /// Bash:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Bash.lua:unset")
    }

    /// Bash:set_complete()
    fn set_complete(&self, _k: &str, _vstr: Option<&str>) {
        todo!("Bash.lua:set_complete")
    }

    /// Bash:set_export_shell_function()
    fn set_export_shell_function(&self, _k: &str, _vstr: Option<&str>) {
        todo!("Bash.lua:set_export_shell_function")
    }

    /// Bash:real_shell()
    fn real_shell(&self) -> bool {
        true
    }

}
