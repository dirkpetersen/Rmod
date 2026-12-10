//! Port of src/computeHashSum.in.lua.

use crate::lval::{LTbl, LVal};
use crate::main_control::{self, set_mcp, set_MCP, set_MCPQ};
use crate::tools::optiks::{Action, Optiks, OptiksArgs, OptiksOption};
use crate::tools::{cosmic, dbg};

fn opt(name: &[&str], dest: &str, action: Action, default: Option<LVal>, help: Option<&str>) -> OptiksOption {
    OptiksOption {
        name: name.iter().map(|s| s.to_string()).collect(),
        dest: dest.into(),
        action,
        default,
        help: help.map(String::from),
        type_: Default::default(),
        system: false,
    }
}

/// options(): parse the command line into optionTbl.
fn options(args: &[String]) -> (LTbl, Vec<String>) {
    let mut p = Optiks::new(OptiksArgs { usage: Some("Usage: computeHashSum [options] file".into()), version: Some("1.0".into()), ..Default::default() });
    p.add_option(opt(&["-v", "--verbose"], "verbosityLevel", Action::Count, None, None));
    p.add_option(opt(&["--fullName"], "fullName", Action::Store, None, Some("Full name of the module file")));
    p.add_option(opt(&["--userName"], "userName", Action::Store, None, Some("User name of the module file")));
    p.add_option(opt(&["--MODULEPATH"], "mpath", Action::Store, None, Some("The current MODULEPATH")));
    p.add_option(opt(&["--sn"], "sn", Action::Store, None, Some("shortname of the module file")));
    p.add_option(opt(&["-D", "-d", "--debug"], "debug", Action::StoreTrue, Some(LVal::Bool(false)), Some("debug flag")));
    p.add_option(opt(&["--indentLevel"], "indentLevel", Action::Store, Some(LVal::Str("0".into())), Some("indent level for Dbg")));
    p.parse(args)
}

pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    crate::mt::remove_env_mt(); // so the env ModuleTable does not pollute isloaded()
    crate::hub::Hub::singleton_safe(false);
    let frame_stk = crate::frame_stk::FrameStk::singleton();
    let shell_nm = "bash";
    crate::shells::base_shell::set_shell(crate::shells::base_shell::build(shell_nm));
    let (opt_t, pargs) = options(&args);
    let get = |k: &str| opt_t.get(&k.into()).filter(|v| v.truthy()).map(LVal::to_lua_string);
    if get("debug").is_some() {
        dbg::activate_debug(1, get("indentLevel").and_then(|s| s.parse().ok()));
    }
    dbg::start(&["computeHashSum()"]);
    crate::utils::initialize_lmod();
    set_MCP(main_control::build("computeHash", Some("load")));
    set_MCPQ(main_control::build("computeHash", Some("load")));
    set_mcp(main_control::build("computeHash", Some("load")));

    let fname = pargs.first().cloned().unwrap_or_default();
    let (sn, full_name) = (get("sn").unwrap_or_default(), get("fullName").unwrap_or_default());
    let entry_t = crate::mname::EntryT {
        sn: sn.clone(),
        user_name: get("userName").unwrap_or_default(),
        fn_: fname.clone(),
        version: crate::utils::extract_version(&full_name, &sn),
        wv: None,
    };
    let mname = crate::mname::MName::new_from_entry("entryT", entry_t);
    frame_stk.borrow_mut().push(&mname);
    crate::load_module_file::load_module_file(&crate::load_module_file::LoadArgs {
        file: fname,
        shell: shell_nm.into(),
        report_err: true,
        ..Default::default()
    });
    frame_stk.borrow_mut().pop();
    let a = crate::my_globals::show_results_a();
    let s = a.concat();
    dbg::text_a(&format!("Text to Hash for: {full_name}"), &a);
    // Lua tests optionTbl.verbose, which no option sets (dest is verbosityLevel): never true.
    if get("verbose").is_some() {
        eprint!("{s}");
    }
    // os.tmpname(): created with O_EXCL, so the write below cannot follow a planted link.
    let Ok(tmpfn) = crate::lua::host::temp_name().map(|b| crate::tools::bytes::decode(&b)) else { return 1 };
    if std::fs::write(crate::tools::bytes::path(&tmpfn), crate::tools::bytes::encode(&s)).is_err() {
        return 1;
    }
    let Some(hash_sum) = cosmic::value("LMOD_HASHSUM_PATH") else {
        main_control::error(&*main_control::mcp(), &crate::tools::i18n::msg_args(&[("msg", "e_Failed_Hashsum".into())]));
        return 1;
    };
    let result = crate::tools::capture::capture(&format!("{hash_sum} '{}'", tmpfn.replace('\'', r"'\''")), None).0;
    let _ = std::fs::remove_file(crate::tools::bytes::path(&tmpfn));
    let hash = result.split(' ').next().unwrap_or_default();
    dbg::print(&["hash value: ", hash, "\n"]);
    println!("{hash}");
    dbg::fini("computeHashSum");
    0
}
