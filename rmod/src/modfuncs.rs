//! Port of src/modfuncs.lua.
//!
//! Every modulefile function has the same Lua-facing signature, so
//! lua/sandbox.rs can register them in a loop (see `MODFUNCS`).
//! Each one validates its args (l_build_check_argT) into an `ArgT`,
//! picks the mcp (l_chose_mcp) and calls the MainControl action.

use crate::lval::{LTbl, LVal};
use omnilua::{Lua, Result, Value, Variadic};

/// Validated argument table of a modulefile call (argT in modfuncs.lua).
/// `pos` are the positional args (`argT[1..n]`, `None` = nil), `named` the
/// string keys (`priority`, `delim`, `kind`, `respect`, `modeA`, ...).
#[derive(Debug, Clone, Default)]
pub struct ArgT {
    pub cmd_name: String,
    pub pos: Vec<Option<LVal>>,
    pub named: LTbl,
}

impl ArgT {
    /// `argT[i]` as a string (1-based like Lua); numbers/bools via tostring.
    pub fn str(&self, i: usize) -> Option<String> {
        self.pos.get(i - 1).cloned().flatten().map(|v| v.to_lua_string())
    }
    pub fn get(&self, key: &str) -> Option<&LVal> {
        self.named.get(&key.into())
    }
}

pub type ModFn = fn(&Lua, Variadic<Value>) -> Result<Variadic<Value>>;

macro_rules! modfuncs {
    ($($lua:literal => $f:ident),* $(,)?) => {
        $(
            pub fn $f(_lua: &Lua, _args: Variadic<Value>) -> Result<Variadic<Value>> {
                todo!(concat!("src/modfuncs.lua:", $lua))
            }
        )*
        /// (name in sandbox_env, function). Order follows src/sandbox.lua.
        pub const MODFUNCS: &[(&str, ModFn)] = &[$(($lua, $f as ModFn)),*];
    };
}

// Names on the left are the sandbox_env keys from src/sandbox.lua.
modfuncs! {
    "load" => load_module, "load_any" => load_any, "try_load" => try_load,
    "try_add" => try_add, "mgrload" => mgrload, "unload" => unload,
    "always_load" => always_load, "depends_on" => depends_on,
    "depends_on_any" => depends_on_any, "atleast" => atleast, "atmost" => atmost,
    "between" => between, "latest" => latest, "prepend_path" => prepend_path,
    "append_path" => append_path, "remove_path" => remove_path, "setenv" => setenv,
    "pushenv" => pushenv, "unsetenv" => unsetenv, "add_property" => add_property,
    "remove_property" => remove_property, "set_alias" => set_alias,
    "unset_alias" => unset_alias, "set_shell_function" => set_shell_function,
    "unset_shell_function" => unset_shell_function, "prereq" => prereq,
    "prereq_any" => prereq_any, "conflict" => conflict, "family" => family,
    "inherit" => inherit, "whatis" => whatis, "help" => help,
    "extensions" => extensions, "source_sh" => source_sh, "complete" => complete,
    "uncomplete" => uncomplete, "export_shell_function" => export_shell_function,
    "purge" => purge, "haveDynamicMPATH" => have_dynamic_mpath,
    "LmodBreak" => lmod_break, "LmodMsgRaw" => lmod_msg_raw, "LmodError" => lmod_error,
    "LmodMessage" => lmod_message, "LmodVersion" => lmod_version,
    "LmodWarning" => lmod_warning, "LmodSystemError" => lmod_system_error,
    "convertToCanonical" => convert_to_canonical, "hierarchyA" => hierarchy_a,
    "isPending" => is_pending, "isloaded" => isloaded, "isAvail" => is_avail,
    "loaded_modules" => loaded_modules, "mode" => mode,
    "moduleStackTraceBack" => module_stack_trace_back, "myConfig" => my_config,
    "myFileName" => my_file_name, "myModuleFullName" => my_module_full_name,
    "myModuleName" => my_module_name, "myModuleUsrName" => my_module_usr_name,
    "myModuleUsrAndAliasName" => my_module_usr_and_alias_name,
    "myModuleFullNameAndAlias" => my_module_full_name_and_alias,
    "myModuleVersion" => my_module_version, "myShellName" => my_shell_name,
    "myShellType" => my_shell_type, "protected_getenv" => protected_getenv,
    "requireFullName" => require_full_name, "userInGroup" => user_in_group,
    "userInGroups" => user_in_groups, "colorize" => colorize,
    "color_banner" => color_banner, "is_spider" => is_spider,
    "always_unload" => always_unload, "subprocess" => subprocess,
    "capture" => capture, "UUIDString" => uuid_string, "execute" => execute,
}
