//! Port of settarg/utils.lua.

use crate::lval::LVal;
use crate::tools::file_ops::path_join;
use crate::tools::bytes::var;

/// findFileInTree(fn): nearest dir at or above cwd (but not "/") holding `fname`.
pub fn find_file_in_tree(fname: &str) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors()
        .take_while(|d| d.parent().is_some())
        .find(|d| std::fs::File::open(d.join(fname)).is_ok())
        .map(|d| path_join(&[&d.to_string_lossy(), fname]))
}

/// STError(...): print a settarg error to stderr (does not exit).
pub fn st_error(args: &[&str]) {
    eprint!("\nSettarg has detected the following error: {}\n", args.concat());
}

/// Join env vars <prefix>001_, <prefix>002_, ... (count limited by <prefix>_Sz_) and decode.
pub fn get_chunked(prefix: &str) -> Option<String> {
    let sz = var(format!("{prefix}_Sz_")).ok().and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(usize::MAX);
    let s: String = (1..=sz).map_while(|i| var(format!("{prefix}{i:03}_")).ok()).collect();
    (!s.is_empty()).then(|| crate::tools::base64::decode64(&s))
}

/// getSTT(): decoded _SettargTable_ from env blocks.
pub fn get_stt() -> Option<String> {
    get_chunked("_SettargTable")
}

/// Run a chunk that assigns global `name` (e.g. "_ModuleTable_={...}") and return that global.
pub fn load_global(code: &str, name: &str) -> Result<LVal, String> {
    let lua = crate::lua::host::new_lua();
    lua.load(code).exec().map_err(|e| e.to_string())?;
    let v: omnilua::Value = lua.globals().get(name).map_err(|e| e.to_string())?;
    Ok(crate::lua::bridge::to_lval(&v).unwrap_or(LVal::Tbl(Default::default())))
}

/// tostring() for strings and numbers, None for anything else.
pub fn lstr(v: &LVal) -> Option<String> {
    match v {
        LVal::Str(_) | LVal::Int(_) | LVal::Num(_) => Some(v.to_lua_string()),
        _ => None,
    }
}

/// ipairs(t) values as strings (non-strings skipped).
pub fn ipairs_str(t: &crate::lval::LTbl) -> Vec<String> {
    (1..).map_while(|i| t.get(&crate::lval::LKey::Int(i))).filter_map(lstr).collect()
}
