//! Port of shells/Rc.lua.

use super::base_shell::{BaseShell, ExpandT, ShellBase};

/// Rc.lua class.
pub struct Rc {
    pub base: ShellBase,
}

impl Rc {
    /// Rc:create()
    pub fn new() -> Self {
        Rc { base: ShellBase::new("rc", Some("rc")) }
    }
}


impl BaseShell for Rc {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Rc:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {
        todo!("Rc.lua:set_alias")
    }

    /// Rc:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Rc.lua:expandVar")
    }

    /// Rc:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("Rc.lua:echo")
    }

    /// Rc:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Rc.lua:unset")
    }

    /// Rc:real_shell()
    fn real_shell(&self) -> bool {
        true
    }

}
