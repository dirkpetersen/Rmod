//! Port of src/printEnvT.lua.
//!
//! A helper program run by convertSh2MF (`printEnvT <name> normal|exportFuncs`):
//! it writes the environment as a serialized Lua table to stdout.

/// main(): `args[0]` = table name (default "envT"), `args[1]` = kind
/// ("normal" drops BASH_FUNC_*, "exportFuncs" keeps only those). Returns the exit code.
pub fn main(_args: &[String]) -> i32 {
    todo!("printEnvT.lua:main")
}
