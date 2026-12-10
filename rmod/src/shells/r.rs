//! Port of shells/R.lua.

use super::base_shell::{BaseShell, ShellBase};

/// R.lua class.
pub struct R {
    pub base: ShellBase,
}

impl R {
    /// R:create()
    pub fn new() -> Self {
        R { base: ShellBase::new("r", None) }
    }
}


impl BaseShell for R {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// R:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("R.lua:echo")
    }

    /// R:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("R.lua:expandVar")
    }

    /// R:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("R.lua:unset")
    }

    /// R:report_failure()
    fn report_failure(&self) {
        todo!("R.lua:report_failure")
    }

    /// R:report_success()
    fn report_success(&self) {
        todo!("R.lua:report_success")
    }

}
