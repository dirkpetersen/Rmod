//! Port of shells/R.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::tools::string_utils::double_quote_string as dq;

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

    /// R:echo(): to stderr.
    fn echo(&self, args: &[&str]) {
        self.echo_stderr(args);
    }

    /// R:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        out(&format!("Sys.setenv(\"{k}\"={});\n", dq(v)));
    }

    /// R:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&format!("Sys.unsetenv(\"{k}\")\n"));
    }

    /// R:report_failure()
    fn report_failure(&self) {
        out("mlstatus <- FALSE\n");
    }

    /// R:report_success()
    fn report_success(&self) {
        out("mlstatus <- TRUE\n");
    }
}
