//! Port of src/myConfig.lua.

use crate::lval::{array, LVal};
use crate::tools::capture::capture;
use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    /// s_configT
    static CONFIG_T: RefCell<BTreeMap<String, LVal>> = RefCell::new(BTreeMap::new());
}

/// Global `myConfig(key)` (Lua visible): "username" -> Str,
/// "usergroups" -> array Tbl, "shelltype" -> Str; else None. Cached per key.
pub fn my_config(key: &str) -> Option<LVal> {
    if let Some(v) = CONFIG_T.with(|c| c.borrow().get(key).cloned()) {
        return Some(v);
    }
    let rt = crate::options::master_tbl().borrow().rt;
    let result = match key {
        "username" if rt => LVal::Str("lmodTestUser".into()),
        "username" => LVal::Str(capture("id -u -n 2> /dev/null", None).0.replace('\n', "")),
        "usergroups" => {
            let s = capture("id -G -n 2> /dev/null", None).0.replace('\n', "");
            let mut a: Vec<LVal> = crate::tools::string_utils::split(&s, " ").into_iter().map(LVal::Str).collect();
            if rt {
                a.push(LVal::Str("lmodTestGroup".into()));
            }
            LVal::Tbl(array(a))
        }
        "shelltype" => LVal::Str(crate::shells::base_shell::shell().name()),
        _ => return None,
    };
    CONFIG_T.with(|c| c.borrow_mut().insert(key.to_string(), result.clone()));
    Some(result)
}

/// `myConfig("username")` typed for MRC.
pub fn username() -> String {
    my_config("username").and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// `myConfig("usergroups")` typed for MRC.
pub fn usergroups() -> Vec<String> {
    match my_config("usergroups") {
        Some(LVal::Tbl(t)) => t.values().map(|v| v.to_lua_string()).collect(),
        _ => Vec::new(),
    }
}
