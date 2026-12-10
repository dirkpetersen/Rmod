//! Port of settarg/ModifyPath.lua.

use crate::settarg::cmd_line_options::option_tbl;
use crate::tools::bytes::var;

/// ModifyPath(): put $TARG into PATH (replacing the old $TARG), sets option_tbl().env_vars_tbl["PATH"].
pub fn modify_path() {
    let o = option_tbl();
    let mut o = o.borrow_mut();
    let old_targ = var("TARG").unwrap_or_default();
    let targ = o.env_vars_tbl.get("TARG").cloned().flatten().unwrap_or_default();
    let loc = o.targ_path_loc.clone().unwrap_or_else(|| "empty".into());
    let mut path = var("PATH").unwrap_or_default();
    let w_path = format!(":{path}:");
    let w_old = format!(":{old_targ}:");
    let w_targ = if targ.is_empty() || loc == "empty" { ":".to_string() } else { format!(":{targ}:") };
    if w_old == "::" || !w_path.contains(&w_old) {
        path = if loc == "last" { format!("{path}{w_targ}") } else { format!("{w_targ}{path}") };
    } else {
        path = w_path.replace(&w_old, &w_targ);
    }
    if path.starts_with(':') {
        path.remove(0);
    }
    if path.ends_with(':') {
        path.pop();
    }
    o.env_vars_tbl.insert("PATH".into(), Some(path));
}
