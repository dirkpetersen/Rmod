//! Port of tools/MF_TCL.lua.

use crate::tools::mf_base::MfBase;

/// MF_TCL writer.
pub struct MfTcl;

impl MfBase for MfTcl {
    fn name(&self) -> &'static str {
        "TCL"
    }
    fn setenv(&self, k: &str, v: &str) -> String {
        format!("setenv {k} {{{v}}}")
    }
    fn prepend_path(&self, k: &str, v: &str) -> String {
        format!("prepend-path {k} {{{v}}}")
    }
    fn append_path(&self, k: &str, v: &str) -> String {
        format!("append-path {k} {{{v}}}")
    }
    fn alias(&self, k: &str, v: &str) -> String {
        format!("set-alias {k} {{{v}}}")
    }
    fn shell_function(&self, k: &str, v: &str) -> String {
        format!("set-function {k} {{{v}}}")
    }
    fn complete(&self, shell_name: &str, k: &str, v: &str) -> Option<String> {
        Some(format!("complete {shell_name} {k} {{{v}}}"))
    }
    fn export_shell_function(&self, _k: &str) -> String {
        String::new()
    }
    fn header(&self) -> Option<String> {
        Some("#%Module".to_string())
    }
}
