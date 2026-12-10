//! Port of shells/Bare.lua.

use super::base_shell::{BaseShell, ExpandT, ShellBase};
use super::base_shell::err;
use crate::tools::string_utils::multi_escaped;

/// Bare.lua class.
pub struct Bare {
    pub base: ShellBase,
}

impl Bare {
    /// Bare:create()
    pub fn new() -> Self {
        Bare { base: ShellBase::new("bare", Some("bare")) }
    }
}

impl BaseShell for Bare {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Bare:expand(tbl): "k: v" lines to stderr.
    fn expand_entries(&self, entries: &[(String, ExpandT)]) {
        let a: Vec<String> = entries
            .iter()
            .map(|(k, t)| {
                let v = match &t.vstr {
                    None => "false".to_string(),
                    // shortcut: Lua prints the table address here ("table: 0x..."); nobody parses it.
                    Some(v) => v.to_lua_string(),
                };
                format!("{k}: {}", multi_escaped(&v))
            })
            .collect();
        err(&(a.join("\n") + "\n"));
    }

    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {}

    fn unset(&self, _k: &str, _v_type: Option<&str>) {}
}
