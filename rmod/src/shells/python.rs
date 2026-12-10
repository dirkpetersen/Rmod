//! Port of shells/Python.lua.

use super::base_shell::{BaseShell, ShellBase};

/// Python.lua class.
pub struct Python {
    pub base: ShellBase,
}

impl Python {
    /// Python:create()
    pub fn new() -> Self {
        Python { base: ShellBase::new("python", Some("python")) }
    }
}


impl BaseShell for Python {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Python:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("Python.lua:echo")
    }

    /// Python:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Python.lua:expandVar")
    }

    /// Python:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Python.lua:unset")
    }

    /// Python:initialize()
    fn initialize(&self) {
        todo!("Python.lua:initialize")
    }

    /// Python:report_failure()
    fn report_failure(&self) {
        todo!("Python.lua:report_failure")
    }

    /// Python:report_success()
    fn report_success(&self) {
        todo!("Python.lua:report_success")
    }

}
