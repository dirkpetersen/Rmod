//! Port of shells/Perl.lua.

use super::base_shell::{BaseShell, ShellBase};

/// Perl.lua class.
pub struct Perl {
    pub base: ShellBase,
}

impl Perl {
    /// Perl:create()
    pub fn new() -> Self {
        Perl { base: ShellBase::new("perl", Some("perl")) }
    }
}


impl BaseShell for Perl {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Perl:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("Perl.lua:echo")
    }

    /// Perl:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Perl.lua:expandVar")
    }

    /// Perl:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Perl.lua:unset")
    }

    /// Perl:report_failure()
    fn report_failure(&self) {
        todo!("Perl.lua:report_failure")
    }

    /// Perl:report_success()
    fn report_success(&self) {
        todo!("Perl.lua:report_success")
    }

}
