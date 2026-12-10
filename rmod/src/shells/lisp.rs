//! Port of shells/Lisp.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::tools::string_utils::multi_escaped;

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

impl BaseShell for Lisp {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Lisp:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("(setenv \"{k}\" \"{}\")\n", multi_escaped(v)));
        }
    }

    /// Lisp:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("(setenv \"{k}\" nil)\n"));
        }
    }

    /// Lisp:report_failure()
    fn report_failure(&self) {
        out("t\n");
    }
}
