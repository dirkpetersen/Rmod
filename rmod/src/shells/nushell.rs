//! Port of shells/Nushell.lua.

use super::base_shell::{out, BaseShell, ShellBase};
use crate::utils::path2path_a;

/// Nushell.lua class.
pub struct Nushell {
    pub base: ShellBase,
}

impl Nushell {
    /// Nushell:create()
    pub fn new() -> Self {
        Nushell { base: ShellBase::new("nushell", Some("nushell")) }
    }
}

/// l_quoteValue: first raw-string delimiter pair not found in the value.
fn quote_value(v: &str) -> String {
    for n in 1..=6 {
        let h = "#".repeat(n);
        let (l, r) = (format!("r{h}'"), format!("'{h}"));
        if !v.contains(&l) && !v.contains(&r) {
            return format!("{l}{v}{r}");
        }
    }
    format!("r#'{v}'#")
}

impl BaseShell for Nushell {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Nushell:expandVar(): path vars become lists of raw strings.
    fn expand_var(&self, k: &str, v: &str, v_type: Option<&str>) {
        if v_type == Some("path") && !k.starts_with("__LMOD_REF_COUNT_") && k != "MODULEPATH" {
            let pa = path2path_a(Some(v), ":", false);
            let qa: Vec<String> = if k.starts_with("__LMOD_STACK_") { pa } else { pa.iter().map(|p| quote_value(p)).collect() };
            out(&format!("$env.{k} = [{},];\n", qa.join(", ")));
        } else {
            out(&format!("$env.{k} = {};\n", quote_value(v)));
        }
    }

    /// Nushell:unset()
    fn unset(&self, k: &str, _v_type: Option<&str>) {
        out(&format!("$env.{k} = $nothing\n"));
    }

    /// Nushell:real_shell()
    fn real_shell(&self) -> bool {
        true
    }
}
