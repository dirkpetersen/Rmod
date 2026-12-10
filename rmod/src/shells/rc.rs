//! Port of shells/Rc.lua.

use super::base_shell::{out, BaseShell, ExpandT, ShellBase};
use super::base_shell::echo_quoted;

/// Rc.lua class.
pub struct Rc {
    pub base: ShellBase,
}

impl Rc {
    /// Rc:create()
    pub fn new() -> Self {
        Rc { base: ShellBase::new("rc", Some("rc")) }
    }
}

impl BaseShell for Rc {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Rc:set_alias()
    // shortcut: Lua crashes on an unset alias for rc; here it is an empty body.
    fn set_alias(&self, k: &str, t: &ExpandT) {
        out(&format!("fn {k} {{ {} $* }}\n", t.vstr_str().unwrap_or("")));
    }

    /// Rc:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("{k}='{}';\n", v.replace('\'', "''")));
        }
    }

    /// Rc:echo()
    fn echo(&self, args: &[&str]) {
        echo_quoted(args, |l| l.replace('\'', "''"));
    }

    /// Rc:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("{k}=()\n"));
        }
    }

    /// Rc:real_shell()
    fn real_shell(&self) -> bool {
        true
    }
}
