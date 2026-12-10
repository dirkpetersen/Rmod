//! Port of tools/MF_Lua.lua.

use crate::tools::mf_base::MfBase;

/// MF_Lua writer.
pub struct MfLua;

impl MfBase for MfLua {
    fn name(&self) -> &'static str {
        todo!("MF_Lua.lua:my_name")
    }
    fn setenv(&self, _k: &str, _v: &str) -> String {
        todo!("MF_Lua.lua:setenv")
    }
    fn prepend_path(&self, _k: &str, _v: &str) -> String {
        todo!("MF_Lua.lua:prepend_path")
    }
    fn append_path(&self, _k: &str, _v: &str) -> String {
        todo!("MF_Lua.lua:append_path")
    }
    fn alias(&self, _k: &str, _v: &str) -> String {
        todo!("MF_Lua.lua:alias")
    }
    fn shell_function(&self, _k: &str, _v: &str) -> String {
        todo!("MF_Lua.lua:shell_function")
    }
    fn complete(&self, _shell_name: &str, _k: &str, _v: &str) -> Option<String> {
        todo!("MF_Lua.lua:complete")
    }
    fn export_shell_function(&self, _k: &str) -> String {
        todo!("MF_Lua.lua:export_shell_function")
    }
}
