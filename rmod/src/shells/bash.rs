//! Port of shells/Bash.lua.

use super::base_shell::{out, BaseShell, ExpandT, ShellBase};
use super::base_shell::{shell_func, strip_semi, unwrap_kind};
use crate::tools::string_utils::multi_escaped;

/// Bash.lua class.
pub struct Bash {
    pub base: ShellBase,
}

impl Bash {
    /// Bash:create()
    pub fn new() -> Self {
        Bash { base: ShellBase::new("bash", Some("sh")) }
    }
}

/// Bash `gsub("\n%s*\n","\n")`: a newline, whitespace, then the last newline of that run.
fn collapse_blank_lines(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut r = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\n' {
            let mut j = i + 1;
            let mut last = None;
            while j < c.len() && matches!(c[j], ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r') {
                if c[j] == '\n' {
                    last = Some(j)
                }
                j += 1;
            }
            if let Some(m) = last {
                r.push('\n');
                i = m + 1;
                continue;
            }
        }
        r.push(c[i]);
        i += 1;
    }
    r
}

impl BaseShell for Bash {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Bash:set_alias()
    fn set_alias(&self, k: &str, t: &ExpandT) {
        match t.vstr_str() {
            None => out(&format!("unalias {k} 2> /dev/null || true;\n")),
            Some(v) => out(&format!("alias {k}={};\n", multi_escaped(strip_semi(v)))),
        }
    }

    /// Bash:set_shell_function()
    fn set_shell_function(&self, k: &str, t: &ExpandT) {
        match shell_func(t) {
            None => out(&format!("unset -f {k} 2> /dev/null || true;\n")),
            Some((b, _)) => {
                let f = collapse_blank_lines(strip_semi(&b));
                out(&format!("{k} () {{ {}; \n}};\n", f.strip_suffix('\n').unwrap_or(&f)));
            }
        }
    }

    /// Bash:expandVar()
    fn expand_var(&self, k: &str, v: &str, _v_type: Option<&str>) {
        if k.contains('.') {
            return;
        }
        out(&format!("{k}={};\nexport {k};\n", multi_escaped(v).replace('\n', "\"\n\"")));
    }

    /// Bash:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        if !k.contains('.') {
            out(&format!("unset {k};\n"));
        }
    }

    /// Bash:set_complete()
    fn set_complete(&self, k: &str, vstr: Option<&str>) {
        let n = unwrap_kind("complete", k);
        match vstr {
            Some(v) => out(&format!("[[ -n \"${{BASH_VERSION:-}}\" ]] && complete {v} {n};\n")),
            None => out(&format!("[[ -n \"${{BASH_VERSION:-}}\" ]] && complete -r {n};\n")),
        }
    }

    /// Bash:set_export_shell_function()
    fn set_export_shell_function(&self, k: &str, vstr: Option<&str>) {
        let n = unwrap_kind("export_shell_function", k);
        let cmd = if vstr.is_some() { "export -f" } else { "unset -f" };
        out(&format!("[[ -n \"${{BASH_VERSION:-}}\" ]] && {cmd} {n} 2> /dev/null || true;\n"));
    }

    /// Bash:real_shell()
    fn real_shell(&self) -> bool {
        true
    }
}
