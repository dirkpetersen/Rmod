//! Port of shells/Bare.lua.

use super::base_shell::{BaseShell, ShellBase, VarT};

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

    /// not used: Bare overrides expand
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        unreachable!("Bare has no expandVar")
    }

    /// not used: Bare overrides expand
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        unreachable!("Bare has no unset")
    }

    /// Bare:expand()
    fn expand(&self, _var_t: &VarT) {
        todo!("Bare.lua:expand")
    }

}
