//! Port of src/lmod.in.lua.

use crate::version;
use std::io::Write;

/// `version()`: the banner printed by `--version` and `--config`.
pub fn version() -> String {
    format!("\nModules based on Lua: Version {}\n    https://lmod.readthedocs.io\n\n", version::name())
}

/// Lmod main: `rmod lmod <shell> [options] <sub-command> [args]`.
pub fn main(args: Vec<String>) -> i32 {
    if std::env::var_os("LMOD_RTM_TESTING").is_some() {
        return 0;
    }
    crate::my_globals::init_cosmic();
    // shortcut: until Options (Optiks) and dynamic_shell are ported, handle
    // only `--version` here, before any shell or MainControl is built.
    // The full main (shell, MCP/MCPQ/mcp, initialize_lmod, Options,
    // lmodCmdA dispatch) replaces this.
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).take_while(|a| a.starts_with('-')).collect();
    if rest.iter().any(|a| matches!(*a, "--version" | "-v")) {
        let _ = std::io::stderr().write_all(version().as_bytes());
        return 0;
    }
    todo!("src/lmod.in.lua:main")
}
