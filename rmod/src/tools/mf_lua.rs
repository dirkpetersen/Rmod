//! Port of tools/MF_Lua.lua.

use crate::tools::mf_base::MfBase;
use crate::tools::string_utils::double_quote_string as q;

/// MF_Lua writer.
pub struct MfLua;

impl MfBase for MfLua {
    fn name(&self) -> &'static str {
        "Lmod"
    }
    fn setenv(&self, k: &str, v: &str) -> String {
        format!("setenv({},{})", q(k), q(v))
    }
    fn prepend_path(&self, k: &str, v: &str) -> String {
        format!("prepend_path({},{})", q(k), q(v))
    }
    fn append_path(&self, k: &str, v: &str) -> String {
        format!("append_path({},{})", q(k), q(v))
    }
    fn alias(&self, k: &str, v: &str) -> String {
        format!("set_alias({},{})", q(k), q(v))
    }
    fn shell_function(&self, k: &str, v: &str) -> String {
        format!("set_shell_function({},{},\"\")", q(k), q(v))
    }
    fn complete(&self, shell_name: &str, k: &str, v: &str) -> Option<String> {
        Some(format!("complete({},{},{})", q(shell_name), q(k), q(v)))
    }
    fn export_shell_function(&self, k: &str) -> String {
        format!("export_shell_function({})", q(k))
    }
}
