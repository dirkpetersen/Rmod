//! Port of shells/Csh.lua.

use super::base_shell::{out, BaseShell, ExpandT, ShellBase};
use super::base_shell::{echo_pager, shell_func, unwrap_kind};
use crate::tools::string_utils::multi_escaped;

/// Csh.lua class.
pub struct Csh {
    pub base: ShellBase,
}

impl Csh {
    /// Csh:create()
    pub fn new() -> Self {
        Csh { base: ShellBase::new("csh", Some("csh")) }
    }
}

/// Csh:set_alias with the value: $* -> \!*, $N -> \!:N, trailing "; " dropped.
fn set_alias_str(k: &str, v: Option<&str>) {
    let Some(v) = v else {
        out(&format!("unalias {k};\n"));
        return;
    };
    let mut v = v.replace("$*", "\\!*");
    for d in '0'..='9' {
        v = v.replace(&format!("${d}"), &format!("\\!:{d}"));
    }
    let mut cs = v.chars().rev();
    if let (Some(c), Some(';')) = (cs.next(), cs.next()) {
        if matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r') {
            v.truncate(v.len() - 2);
        }
    }
    out(&format!("alias {k} '{v}';\n"));
}

impl BaseShell for Csh {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Csh:set_alias()
    fn set_alias(&self, k: &str, t: &ExpandT) {
        set_alias_str(k, t.vstr_str());
    }

    /// Csh:set_shell_function(): the csh body as an alias.
    fn set_shell_function(&self, k: &str, t: &ExpandT) {
        let f = shell_func(t);
        set_alias_str(k, Some(f.as_ref().map_or("", |p| p.1.as_str())));
    }

    /// Csh:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("setenv {k} {};\n", multi_escaped(&v.replace('!', "\\!"))));
        }
    }

    /// Csh:echo(): pager on stderr.
    fn echo(&self, args: &[&str]) {
        echo_pager(args);
    }

    /// Csh:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("unsetenv {k};\n"));
        }
    }

    /// Csh:set_complete()
    fn set_complete(&self, k: &str, vstr: Option<&str>) {
        let n = unwrap_kind("complete", k);
        match vstr {
            Some(v) => out(&format!("complete {n} {};\n", multi_escaped(v))),
            None => out(&format!("uncomplete {n};\n")),
        }
    }

    /// Csh:real_shell()
    fn real_shell(&self) -> bool {
        true
    }
}
