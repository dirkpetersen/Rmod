//! Port of tools/MF_TCL.lua.

use crate::tools::mf_base::MfBase;

/// MF_TCL writer.
pub struct MfTcl;

impl MfBase for MfTcl {
    fn name(&self) -> &'static str {
        todo!("MF_TCL.lua:my_name")
    }
    fn setenv(&self, _k: &str, _v: &str) -> String {
        todo!("MF_TCL.lua:setenv")
    }
    fn prepend_path(&self, _k: &str, _v: &str) -> String {
        todo!("MF_TCL.lua:prepend_path")
    }
    fn append_path(&self, _k: &str, _v: &str) -> String {
        todo!("MF_TCL.lua:append_path")
    }
    fn alias(&self, _k: &str, _v: &str) -> String {
        todo!("MF_TCL.lua:alias")
    }
    fn shell_function(&self, _k: &str, _v: &str) -> String {
        todo!("MF_TCL.lua:shell_function")
    }
    fn complete(&self, _shell_name: &str, _k: &str, _v: &str) -> Option<String> {
        todo!("MF_TCL.lua:complete")
    }
    fn export_shell_function(&self, _k: &str) -> String {
        todo!("MF_TCL.lua:export_shell_function")
    }
    fn header(&self) -> Option<String> {
        Some("#%Module".to_string())
    }
}
