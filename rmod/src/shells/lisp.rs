//! Port of shells/Lisp.lua.

use super::base_shell::{BaseShell, ShellBase};

/// Lisp.lua class.
pub struct Lisp {
    pub base: ShellBase,
}

impl Lisp {
    /// Lisp:create()
    pub fn new() -> Self {
        Lisp { base: ShellBase::new("lisp", Some("lisp")) }
    }
}

// Lua defines Lisp.report_failure twice; the second one (writes "t") wins.

impl BaseShell for Lisp {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Lisp:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Lisp.lua:expandVar")
    }

    /// Lisp:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Lisp.lua:unset")
    }

    /// Lisp:report_failure()
    fn report_failure(&self) {
        todo!("Lisp.lua:report_failure")
    }

    /// Lisp:real_shell()
    fn real_shell(&self) -> bool {
        false
    }

}
