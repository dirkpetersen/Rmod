//! Port of shells/JsonShell.lua.

use super::base_shell::{BaseShell, ExpandT, ShellBase};

/// JsonShell.lua class.
pub struct Json {
    pub base: ShellBase,
    /// Json.js: JSON document built up during expand.
    pub js: std::cell::RefCell<String>,
}

impl Json {
    /// JsonShell:create()
    pub fn new() -> Self {
        Json { base: ShellBase::new("json", Some("json")), js: Default::default() }
    }
}


impl BaseShell for Json {
    fn base(&self) -> &ShellBase {
        &self.base
    }

    /// JsonShell:initialize()
    fn initialize(&self) {
        todo!("JsonShell.lua:initialize")
    }

    /// JsonShell:set_alias()
    fn set_alias(&self, _k: &str, _t: &ExpandT) {
        todo!("JsonShell.lua:set_alias")
    }

    /// JsonShell:set_shell_function()
    fn set_shell_function(&self, _k: &str, _t: &ExpandT) {
        todo!("JsonShell.lua:set_shell_function")
    }

    /// JsonShell:expandVar()
    fn expand_var(&self, _k: &str, _v: &str, _v_type: Option<&str>) {
        todo!("JsonShell.lua:expandVar")
    }

    /// JsonShell:unset()
    fn unset(&self, _k: &str, _v_type: Option<&str>) {
        todo!("JsonShell.lua:unset")
    }

    /// JsonShell:echo()
    fn echo(&self, _args: &[&str]) {
        todo!("JsonShell.lua:echo")
    }

    /// JsonShell:report_failure()
    fn report_failure(&self) {
        todo!("JsonShell.lua:report_failure")
    }

    /// JsonShell:report_success()
    fn report_success(&self) {
        todo!("JsonShell.lua:report_success")
    }

}
