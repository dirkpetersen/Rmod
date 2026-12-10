//! Port of shells/Fish.lua.

use super::base_shell::{out, BaseShell, ExpandT, ShellBase};
use super::base_shell::strip_semi;
use crate::tools::string_utils::multi_escaped;

/// Fish.lua class.
pub struct Fish {
    pub base: ShellBase,
}

impl Fish {
    /// Fish:create()
    pub fn new() -> Self {
        Fish { base: ShellBase::new("fish", Some("fish")) }
    }
}

impl BaseShell for Fish {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Fish:set_alias()
    fn set_alias(&self, k: &str, t: &ExpandT) {
        match t.vstr_str() {
            None => out(&format!("functions -e {k};\n")),
            Some(v) => out(&format!("alias {k}='{}';\n", strip_semi(v))),
        }
    }

    /// Fish:expandVar(): path vars become fish lists.
    fn expand_var(&self, k: &str, v: &str, v_type: Option<&str>) {
        let mut v = multi_escaped(v);
        if v_type == Some("path") && !k.starts_with("__LMOD_REF_COUNT_") {
            v = v.replace(':', " ");
        }
        out(&format!("set -x -g {k} {v};\n"));
    }

    /// Fish:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&format!("set -e {k};\n"));
    }

    /// Fish:real_shell()
    fn real_shell(&self) -> bool {
        true
    }
}
