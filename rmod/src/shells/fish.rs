//! Port of shells/Fish.lua.

use super::base_shell::{BaseShell, ExpandT, ShellBase};

/// Fish.lua class.
pub struct Fish {
    pub base: ShellBase,
}

impl Fish {
    /// Fish:create()
    pub fn new() -> Self {
        Fish { base: ShellBase::new("fish", Some("fish")) }
    }
}

// Lua Fish.set_shell_func is never called (BaseShell dispatches set_shell_function), so it is not ported.

impl BaseShell for Fish {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Fish:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {
        todo!("Fish.lua:set_alias")
    }

    /// Fish:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Fish.lua:expandVar")
    }

    /// Fish:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Fish.lua:unset")
    }

    /// Fish:real_shell()
    fn real_shell(&self) -> bool {
        true
    }

}
