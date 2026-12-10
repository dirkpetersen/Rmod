pub mod addto;
pub mod check_module_tree_syntax;
pub mod clear_lmod;
pub mod compute_hash_sum;
pub mod epoch;
pub mod lmod;
pub mod ml;
pub mod settarg_cmd;
pub mod sh_to_modulefile;
pub mod spider;
pub mod spider_cache_support;
pub mod test_file_ops;

/// Multicall entry: `rmod <subcommand> args...`. The subcommand is the old
/// script name without `.in.lua` (see rt/common_funcs.sh rmodRun).
/// If the binary is called through a link named like a subcommand
/// (for example `ml`), that name is used.
pub fn dispatch(argv: Vec<String>) -> i32 {
    let mut exe = argv.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
    if exe == "ml_cmd" {
        exe = "ml".into();
    }
    let (sub, args): (String, Vec<String>) = if !exe.starts_with("rmod") && !exe.is_empty() {
        // Any other link name (myModuleCmd, lmod, ...) runs lmod.
        (if SUBCMDS.contains(&exe.as_str()) { exe } else { "lmod".into() }, argv[1..].to_vec())
    } else if argv.len() > 1 {
        (argv[1].clone(), argv[2..].to_vec())
    } else {
        eprintln!("usage: rmod <{}> args...", SUBCMDS.join("|"));
        return 1;
    };
    match sub.as_str() {
        "lmod" => lmod_catch_panic(args),
        "spider" => spider::main(args),
        "sh_to_modulefile" => sh_to_modulefile::main(args),
        "settarg_cmd" => settarg_cmd::main(args),
        "clearLMOD_cmd" => clear_lmod::main(args),
        "check_module_tree_syntax" => check_module_tree_syntax::main(args),
        "spiderCacheSupport" => spider_cache_support::main(args),
        "epoch" => epoch::main(args),
        "computeHashSum" => compute_hash_sum::main(args),
        "addto" => addto::main(args),
        "ml" | "ml_cmd" => ml::main(args),
        "testFileOps" => test_file_ops::main(args),
        "--version" | "-v" => {
            println!("rmod {}", crate::version::RMOD_VERSION);
            0
        }
        _ => {
            eprintln!("rmod: unknown subcommand: {sub}");
            1
        }
    }
}

/// `lmod::main` with a panic (an rmod bug, or a Lua error Lmod does not catch, such
/// as a bad `-r` pattern) turned into LmodError: message, `false` for the shell, exit 1.
fn lmod_catch_panic(args: Vec<String>) -> i32 {
    use crate::lval::{LKey, LTbl, LVal};
    use std::panic::{catch_unwind, resume_unwind, set_hook, take_hook};
    let default_hook = take_hook();
    set_hook(Box::new(move |info| {
        if std::env::var_os("RUST_BACKTRACE").is_some() {
            default_hook(info);
        }
    }));
    let e = match catch_unwind(|| lmod::main(args)) {
        Ok(rc) => return rc,
        Err(e) => e,
    };
    let msg = match e.downcast_ref::<&str>().map(|m| m.to_string()).or_else(|| e.downcast_ref::<String>().cloned()) {
        Some(m) => m,
        None => resume_unwind(e), // typed payloads (omnilua os.exit) keep their meaning
    };
    let mut t = LTbl::new();
    t.insert(LKey::Int(1), LVal::Str(msg));
    crate::main_control::lmod_error(t);
    1
}

pub const SUBCMDS: &[&str] = &[
    "lmod", "spider", "sh_to_modulefile", "settarg_cmd", "clearLMOD_cmd",
    "check_module_tree_syntax", "spiderCacheSupport", "epoch", "computeHashSum",
    "addto", "ml", "testFileOps",
];
