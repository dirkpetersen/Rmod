//! Port of shells/Nushell.lua.

use super::base_shell::{BaseShell, ShellBase};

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

// Lua Nushell.alias/shellFunc are never called (BaseShell dispatches set_alias/set_shell_function), so they are not ported.

impl BaseShell for Nushell {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// Nushell:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("Nushell.lua:expandVar")
    }

    /// Nushell:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("Nushell.lua:unset")
    }

    /// Nushell:real_shell()
    fn real_shell(&self) -> bool {
        true
    }

}
