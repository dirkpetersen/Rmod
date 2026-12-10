//! Port of src/printEnvT.lua.
//!
//! A helper program run by convertSh2MF (`printEnvT <name> normal|exportFuncs`):
//! it writes the environment as a serialized Lua table to stdout.

use crate::lval::{LTbl, LVal};
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use std::io::Write;

/// `k:find("^BASH_FUNC_.*%%")`: an exported bash function.
fn is_bash_func(k: &str) -> bool {
    k.strip_prefix("BASH_FUNC_").is_some_and(|r| r.contains('%'))
}

/// main(): `args[0]` = table name (default "envT"), `args[1]` = kind
/// ("normal" drops BASH_FUNC_*, "exportFuncs" keeps only those). Returns the exit code.
pub fn main(args: &[String]) -> i32 {
    let kind = args.get(1).map_or("normal", String::as_str);
    let env_t: LTbl = std::env::vars_os()
        .map(|(k, v)| (crate::tools::bytes::decode_os(&k), crate::tools::bytes::decode_os(&v)))
        .filter(|(k, _)| match kind {
            "normal" => !is_bash_func(k),
            "exportFuncs" => is_bash_func(k),
            _ => true,
        })
        .map(|(k, v)| (k.into(), LVal::Str(v)))
        .collect();
    let name = args.first().cloned().unwrap_or_else(|| "envT".into());
    let o = Opts { name: Some(name), indent: Some(String::new()), keep_double_underscore: true, ..Default::default() };
    let _ = std::io::stdout().write_all(&crate::tools::bytes::encode(&serialize_tbl(&o, &LVal::Tbl(env_t))));
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn bash_func_names() {
        assert!(super::is_bash_func("BASH_FUNC_foo%%"));
        assert!(!super::is_bash_func("BASH_FUNC_foo"));
        assert!(!super::is_bash_func("PATH"));
    }
}
