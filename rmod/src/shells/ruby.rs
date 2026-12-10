//! Port of shells/Ruby.lua.

use super::base_shell::{BaseShell, ShellBase};

/// Ruby.lua class.
pub struct Ruby {
    pub base: ShellBase,
}

impl Ruby {
    /// Ruby:create()
    pub fn new() -> Self {
        Ruby { base: ShellBase::new("ruby", Some("ruby")) }
    }
}


impl BaseShell for Ruby {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Ruby:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("Ruby.lua:echo")
    }

    /// Ruby:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Ruby.lua:expandVar")
    }

    /// Ruby:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Ruby.lua:unset")
    }

    /// Ruby:initialize()
    fn initialize(&self) {
        todo!("Ruby.lua:initialize")
    }

    /// Ruby:report_failure()
    fn report_failure(&self) {
        todo!("Ruby.lua:report_failure")
    }

    /// Ruby:report_success()
    fn report_success(&self) {
        todo!("Ruby.lua:report_success")
    }

}
