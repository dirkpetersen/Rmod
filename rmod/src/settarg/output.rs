//! Port of settarg/Output.lua.

use crate::settarg::base_shell::SettargShell;
use crate::settarg::cmd_line_options::option_tbl;

/// Output(shell): shell.expand(option_tbl().env_vars_tbl)
pub fn output(shell: &dyn SettargShell) {
    let env = option_tbl().borrow().env_vars_tbl.clone();
    shell.expand(&env);
}
