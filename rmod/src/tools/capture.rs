//! Port of tools/capture.lua.

use std::collections::BTreeMap;

/// `capture(cmd, envT)` -> (stdout, success). envT vars are set only for
/// the command (false/None value unsets).
pub fn capture(_cmd: &str, _env_t: Option<&BTreeMap<String, Option<String>>>) -> (String, bool) {
    todo!("capture.lua:capture")
}
