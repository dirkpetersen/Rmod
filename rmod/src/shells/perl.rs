//! Port of shells/Perl.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::tools::string_utils::double_quote_string as dq;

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

    /// Perl:echo(): to stderr.
    fn echo(&self, args: &[&str]) {
        self.echo_stderr(args);
    }

    /// Perl:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        out(&format!("$ENV{{{k}}}={};\n", dq(v).replace('@', "\\@")));
    }

    /// Perl:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&format!("delete $ENV{{{k}}};\n"));
    }

    /// Perl:report_failure()
    fn report_failure(&self) {
        out("$_mlstatus = 0;\n");
    }

    /// Perl:report_success()
    fn report_success(&self) {
        out("$_mlstatus = 1;\n");
    }
}
