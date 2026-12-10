//! Port of src/mrc_sandbox.lua.

use omnilua::{Lua, Result, Table};

/// Build mrc_sandbox_env: crate::mrc_funcs::MRC_FUNCS plus loadfile,
/// require, myConfig, pathJoin, isDir, isFile and the os/io subsets.
pub fn mrc_sandbox_env(_lua: &Lua) -> Result<Table> {
    todo!("mrc_sandbox.lua:mrc_sandbox_env")
}

/// mrc_sandbox_run(untrusted_code): Err(msg) on syntax or runtime error.
pub fn mrc_sandbox_run(_code: &str) -> std::result::Result<(), String> {
    todo!("mrc_sandbox.lua:l_mrc_run5_2")
}
