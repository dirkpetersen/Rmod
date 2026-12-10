//! Port of src/mrc_funcs.lua.
//!
//! Functions callable inside .modulerc.lua files. Each appends entries to
//! ModA (thread-local here; mrc_load resets and takes it).

use crate::lval::LTbl;
use crate::modfuncs::ModFn;
use omnilua::{Lua, Result, Value, Variadic};

macro_rules! mrc_funcs {
    ($($lua:literal => $f:ident),* $(,)?) => {
        $(
            #[doc = concat!("mrc_funcs.lua:", $lua)]
            pub fn $f(_lua: &Lua, _args: Variadic<Value>) -> Result<Variadic<Value>> {
                todo!(concat!("src/mrc_funcs.lua:", $lua))
            }
        )*
        /// (name in mrc_sandbox_env, function).
        pub const MRC_FUNCS: &[(&str, ModFn)] = &[$(($lua, $f as ModFn)),*];
    };
}

mrc_funcs! {
    "module_version" => module_version, "module_alias" => module_alias,
    "module_virtual" => module_virtual, "hide_version" => hide_version,
    "hide_modulefile" => hide_modulefile, "hide" => hide,
    "hideRegex" => hide_regex, "forbid" => forbid, "forbidRegex" => forbid_regex,
}

/// `ModA = {}` (start of mrc_load).
pub fn reset_mod_a() {
    todo!("mrc_load.lua:ModA = {{}}")
}

/// Return ModA and leave it empty.
pub fn take_mod_a() -> Vec<LTbl> {
    todo!("mrc_load.lua:return ModA")
}
