//! Port of shells/Ruby.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::tools::string_utils::double_quote_string as dq;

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

    /// Ruby:echo(): to stderr.
    fn echo(&self, args: &[&str]) {
        self.echo_stderr(args);
    }

    /// Ruby:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        out(&format!("ENV[{}] = {}\n", dq(k), dq(v)));
    }

    /// Ruby:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&format!("ENV[{}] = nil\n", dq(k)));
    }

    /// Ruby:report_failure()
    fn report_failure(&self) {
        out("_mlstatus = false\n");
    }

    /// Ruby:report_success()
    fn report_success(&self) {
        out("_mlstatus = true\n");
    }
}
