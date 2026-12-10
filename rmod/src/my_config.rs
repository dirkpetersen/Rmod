//! Port of src/myConfig.lua.

use crate::lval::LVal;

/// Global `myConfig(key)` (Lua visible): "username" -> Str,
/// "usergroups" -> array Tbl, "shelltype" -> Str; else None. Cached per key.
pub fn my_config(_key: &str) -> Option<LVal> {
    todo!("myConfig.lua:myConfig")
}

/// `myConfig("username")` typed for MRC.
pub fn username() -> String {
    todo!("myConfig.lua:myConfig(username)")
}

/// `myConfig("usergroups")` typed for MRC.
pub fn usergroups() -> Vec<String> {
    todo!("myConfig.lua:myConfig(usergroups)")
}
