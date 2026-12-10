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
    let (sub, args): (String, Vec<String>) = if exe != "rmod" && !exe.is_empty() {
        // Any other link name (myModuleCmd, lmod, ...) runs lmod.
        (if SUBCMDS.contains(&exe.as_str()) { exe } else { "lmod".into() }, argv[1..].to_vec())
    } else if argv.len() > 1 {
        (argv[1].clone(), argv[2..].to_vec())
    } else {
        eprintln!("usage: rmod <{}> args...", SUBCMDS.join("|"));
        return 1;
    };
    match sub.as_str() {
        "lmod" => lmod::main(args),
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

pub const SUBCMDS: &[&str] = &[
    "lmod", "spider", "sh_to_modulefile", "settarg_cmd", "clearLMOD_cmd",
    "check_module_tree_syntax", "spiderCacheSupport", "epoch", "computeHashSum",
    "addto", "ml", "testFileOps",
];
