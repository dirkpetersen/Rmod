//! Port of shells/CMake.lua.

use super::base_shell::{BaseShell, ShellBase};

/// CMake.lua class.
pub struct CMake {
    pub base: ShellBase,
}

impl CMake {
    /// CMake:create()
    pub fn new() -> Self {
        CMake { base: ShellBase::new("cmake", Some("cmake")) }
    }
}


impl BaseShell for CMake {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// CMake:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("CMake.lua:echo")
    }

    /// CMake:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("CMake.lua:expandVar")
    }

    /// CMake:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("CMake.lua:unset")
    }

    /// CMake:report_failure()
    fn report_failure(&self) {
        todo!("CMake.lua:report_failure")
    }

    /// CMake:report_success()
    fn report_success(&self) {
        todo!("CMake.lua:report_success")
    }

}
