//! Port of shells/Python.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::tools::string_utils::double_quote_string as dq;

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

    /// Python:echo(): to stderr.
    fn echo(&self, args: &[&str]) {
        self.echo_stderr(args);
    }

    /// Python:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        out(&format!("os.environ[{}] = {};\n", dq(k), dq(v)));
    }

    /// Python:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&{ let q = dq(k); format!("os.environ[{q}] = ''\ndel os.environ[{q}]\n") });
    }

    /// Python:report_failure()
    fn report_failure(&self) {
        out("_mlstatus = False\n");
    }

    /// Python:report_success()
    fn report_success(&self) {
        out("_mlstatus = True\n");
    }

    /// Python:initialize()
    fn initialize(&self) {
        out("import os\n");
    }
}
