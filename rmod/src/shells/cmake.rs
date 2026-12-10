//! Port of shells/CMake.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::tools::string_utils::double_quote_string as dq;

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

    /// CMake:echo(): to stderr.
    fn echo(&self, args: &[&str]) {
        self.echo_stderr(args);
    }

    /// CMake:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        out(&format!("set(ENV{{{k}}} {})\n", dq(v)));
    }

    /// CMake:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&format!("unset(ENV{{{k}}})\n"));
    }

    /// CMake:report_failure()
    fn report_failure(&self) {
        out("set (_mlstatus FALSE)\n");
    }

    /// CMake:report_success()
    fn report_success(&self) {
        out("set (_mlstatus TRUE)\n");
    }
}
