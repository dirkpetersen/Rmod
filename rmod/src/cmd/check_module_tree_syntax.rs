//! Port of src/check_module_tree_syntax.in.lua.

use crate::cache::{Cache, CacheOpts};
use crate::colorize::colorize;
use crate::frame_stk::FrameStk;
use crate::hook;
use crate::hub::Hub;
use crate::load_module_file::{load_module_file, LoadArgs};
use crate::lua::bridge::{ltbl_to_table, to_string_opt};
use crate::lua::sandbox::{self, with_lua};
use crate::lval::{tbl_len, LKey, LTbl, LVal};
use crate::main_control::{self, MainControl};
use crate::mname::{EntryT, MName};
use crate::mrc::{ModT, MRC};
use crate::mt::MT;
use crate::options::master_tbl;
use crate::shells::base_shell;
use crate::tools::cosmic;
use crate::tools::dbg;
use crate::tools::file_ops::{path_join, path_regularize};
use crate::tools::i18n::i18n;
use crate::tools::optiks::{Action, OptType, Optiks, OptiksArgs, OptiksOption};
use crate::tools::string_utils::split;
use crate::tools::term_width::term_width;
use crate::utils::{build_msg, extract_version, initialize_lmod, set_syntax_mode, setenv_lmod_version, tracing_msg};
use omnilua::Value;
use std::cell::RefCell;
use std::io::Write;

/// errorT = { defaultA = {}, syntaxA = {}, brokenA = {} }
#[derive(Default)]
struct ErrorT {
    default_a: Vec<String>,
    syntax_a: Vec<String>,
    broken_a: Vec<String>,
}

thread_local! {
    /// my_errorMsg
    static MY_ERROR_MSG: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn err(s: &str) {
    let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(&s));
}
fn kstr(k: &LKey) -> String {
    match k {
        LKey::Str(s) => s.clone(),
        LKey::Int(i) => i.to_string(),
        LKey::Bool(b) => b.to_string(),
    }
}
fn tget<'a>(t: &'a LTbl, k: &str) -> Option<&'a LTbl> {
    t.get(&k.into()).and_then(LVal::as_tbl)
}

pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    options(&args);
    let (pargs, debug, dbglvl, preload) = {
        let m = master_tbl();
        let m = m.borrow();
        (m.pargs.clone(), m.debug, m.dbglvl.clone(), m.preload)
    };
    let mut error_t = ErrorT::default();
    base_shell::set_shell(base_shell::build("bash"));

    // initialize lmod with SitePackage and /etc/lmod/lmod_config.lua
    initialize_lmod();
    let _mrc = MRC::singleton();
    MRC::set_display_mode("spider");
    dbg::set_prefix(&colorize(Some("red"), "Lmod"));
    let _hub = Hub::singleton_safe(false);

    let mut mpath_a = Vec::new();
    for v in &pargs {
        for path in split(v, ":") {
            let my_path = path_regularize(&path, false);
            if !my_path.starts_with('/') {
                err(&format!("Each path in MODULEPATH must be absolute: {path}\n"));
                return 1;
            }
            mpath_a.push(my_path);
        }
    }
    crate::tools::bytes::set_var("MODULEPATH", mpath_a.join(":"));
    setenv_lmod_version(); // push Lmod version info into env for modulefiles.

    if debug > 0 || dbglvl.is_some() {
        let lvl = dbglvl.and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(1);
        dbg::activate_debug(debug.max(lvl), None);
    }

    dbg::start(&["module_tree_check main()"]);
    main_control::set_mcp(main_control::build("spider", None));
    main_control::set_MCP(main_control::build("spider", None));
    main_control::set_MCPQ(main_control::build("spider", None));
    let cache = Cache::singleton(CacheOpts { dont_write: true, quiet: true, build_cache: true, build_fresh: true, no_mrc: true });
    let Some(tbls) = Cache::build(&cache, false) else { return 1 };

    main_control::set_MCP(main_control::build("checkSyntax", None));
    main_control::set_MCPQ(main_control::build("checkSyntax", None));
    main_control::set_mcp(main_control::build("checkSyntax", None));
    for m in [main_control::mcp(), main_control::MCP()] {
        m.state().borrow_mut().error_fn = Some(check_syntax_error_handler);
    }
    base_shell::shell().set_active(false);
    set_syntax_mode(true);

    let tracing = cosmic::value("LMOD_TRACING").unwrap_or_default();
    let mut mt = MT::singleton(false).borrow().clone();
    {
        let m = master_tbl();
        let mut m = m.borrow_mut();
        m.module_stack = Vec::new();
        m.dir_stk = Vec::new();
        m.mpath_map_t = LTbl::new();
    }
    let exit = with_lua(|lua| {
        let os: omnilua::Table = lua.globals().get("os").expect("os");
        let exit: Value = os.get("exit").expect("os.exit");
        let nothing = lua.create_function(|_, _: omnilua::Variadic<Value>| Ok(())).expect("l_nothing");
        sandbox::sandbox_set_os_exit(lua, Value::Function(nothing)).expect("sandbox_set_os_exit");
        exit
    });

    let m_list = if preload { preload_m_list() } else { String::new() };
    let quiet_stdio = tracing == "no" && !dbg::active();
    if quiet_stdio {
        sandbox::turn_off_stdio();
    }
    walk_spider_t(&tbls.spider_t.borrow().clone(), &mut mt, &m_list, &mut error_t);
    walk_broken_t(&tbls.broken_t.borrow(), &mut error_t);

    with_lua(|lua| sandbox::sandbox_set_os_exit(lua, exit)).expect("sandbox_set_os_exit");
    if quiet_stdio {
        sandbox::turn_on_stdio();
    }

    let mut ierr = 0;
    if !error_t.default_a.is_empty() {
        err("\nThe following directories have more than one marked default file:\n-----------------------------------------------------------------\n");
        error_t.default_a.sort();
        for e in &error_t.default_a {
            ierr += 1;
            err(&format!("  {e}\n"));
        }
        err("\n");
    }
    if !error_t.syntax_a.is_empty() {
        err("\nThe following modulefile(s) have syntax errors:\n-----------------------------------------------\n");
        error_t.syntax_a.sort();
        for e in &error_t.syntax_a {
            ierr += 1;
            err(&format!("  {e}\n"));
        }
        err("\n");
    }
    if !error_t.broken_a.is_empty() {
        error_t.broken_a.sort();
        err("\nThe following modulefile(s) have illegal names:\n-----------------------------------------------\n");
        for e in &error_t.broken_a {
            ierr += 1;
            err(&format!("  {e}\n"));
        }
    }

    dbg::fini("module_tree_check main");
    let mut out = std::io::stdout();
    if ierr > 0 {
        // Lua print() separates its args with tabs.
        let _ = write!(out, "\n\t{}\t\n\n", colorize(Some("red"), &format!("There were {ierr} possible errors found!")));
        crate::utils::os_exit(1);
    }
    let _ = write!(out, "\nNo errors found\n\n");
    0
}

/// `Use_Preload` mList: LOADEDMODULES plus each module's sn.
fn preload_m_list() -> String {
    let m_list = crate::tools::bytes::var("LOADEDMODULES").unwrap_or_default();
    let mut a = Vec::new();
    for m in split(&m_list, ":") {
        if let Some(i) = m.rfind('/') {
            a.push(m[..i].to_string());
        }
        a.push(m);
    }
    a.join(":")
}

/// walk_spiderT(spiderT, mt, mList, errorT): check_syntax on every modulefile.
fn walk_spider_t(spider_t: &LTbl, mt: &mut MT, m_list: &str, error_t: &mut ErrorT) {
    dbg::start(&["walk_spiderT(spiderT, mt, mList, errorT)"]);
    fn helper(mpath: &str, sn: &str, v: &LTbl, mt: &mut MT, m_list: &str, error_t: &mut ErrorT) {
        if tget(v, "defaultA").is_some_and(|d| tbl_len(d) > 1) {
            error_t.default_a.push(path_join(&[mpath, sn]));
        }
        for (fk, vv) in tget(v, "fileT").into_iter().flatten() {
            let Some(vv) = vv.as_tbl() else { continue };
            let full_name = kstr(fk);
            let fn_ = vv.get(&"fn".into()).and_then(LVal::as_str).unwrap_or("").to_string();
            let m = ModT {
                full_name: full_name.clone(),
                sn: sn.into(),
                fn_: Some(fn_.clone()),
                mpath: vv.get(&"mpath".into()).and_then(LVal::as_str).map(String::from),
                ..Default::default()
            };
            let visible = MRC::singleton().borrow().is_visible(&m).is_visible;
            if visible {
                check_syntax(mpath, mt, m_list, sn, &fn_, &full_name, &mut error_t.syntax_a);
            }
        }
        for (name, vv) in tget(v, "dirT").into_iter().flatten() {
            if let Some(vv) = vv.as_tbl() {
                helper(mpath, &kstr(name), vv, mt, m_list, error_t);
            }
        }
    }
    for (mk, vv) in spider_t {
        let mpath = kstr(mk);
        if mpath == "version" {
            continue;
        }
        for (sn, v) in vv.as_tbl().into_iter().flatten() {
            if let Some(v) = v.as_tbl() {
                helper(&mpath, &kstr(sn), v, mt, m_list, error_t);
            }
        }
    }
    dbg::fini("walk_spiderT");
}

/// walk_brokenT(brokenT, errorT)
fn walk_broken_t(broken_t: &LTbl, error_t: &mut ErrorT) {
    dbg::start(&["walk_brokenT(brokenT,  errorT)"]);
    for broken_a in broken_t.values().filter_map(LVal::as_tbl) {
        for i in 1..=tbl_len(broken_a) as i64 {
            let Some(entry) = broken_a.get(&LKey::Int(i)).and_then(LVal::as_tbl) else { continue };
            let s = |k: &str| entry.get(&k.into()).map(LVal::to_lua_string).unwrap_or_default();
            let msg = i18n(&s("issue"), &LTbl::new()).unwrap_or_else(|| "Unknown Error Message".into());
            error_t.broken_a.push(format!("ModuleName: \"{}\", fn: \"{}\" Error: {msg}\n", s("fullName"), s("fn")));
        }
    }
}

/// check_syntax(mpath, mt, mList, sn, fn, fullName, errorA): load one file in check-syntax mode.
fn check_syntax(mpath: &str, mt: &mut MT, m_list: &str, sn: &str, fname: &str, full_name: &str, error_a: &mut Vec<String>) {
    dbg::start(&["check_syntax(mpath=\"", mpath, "\", mList=\"", m_list, "\", sn=\"", sn, "\", fn= \"", fname, "\", fullName=\"", full_name, "\"...)"]);
    let tracing = cosmic::value("LMOD_TRACING").unwrap_or_default();
    let frame_stk = FrameStk::singleton();
    let entry_t = EntryT {
        sn: sn.into(),
        fn_: fname.into(),
        version: extract_version(full_name, sn),
        user_name: full_name.into(),
        wv: None,
    };
    MY_ERROR_MSG.with(|m| *m.borrow_mut() = None);

    // l_loadMe(entryT)
    let mut mname = MName::new_from_entry("entryT", entry_t);
    frame_stk.borrow_mut().push(&mname);
    mt.add(&mut mname, "pending", None);
    if tracing == "yes" {
        tracing_msg(&["check_syntax Loading: ", full_name, " (fn: ", fname, ")"]);
    }
    load_module_file(&LoadArgs {
        file: fname.into(),
        shell: "bash".into(),
        m_list: Some(m_list.into()),
        help: true,
        report_err: true,
        forbidden_t: LTbl::new(),
    });
    let top_mt = frame_stk.borrow().mt();
    top_mt.borrow_mut().set_status(sn, "active");
    frame_stk.borrow_mut().pop();

    if let Some(m) = MY_ERROR_MSG.with(|m| m.borrow_mut().take()) {
        error_a.push(m);
    }
    dbg::fini("check_syntax");
}

/// check_syntax_error_handler(self, ...): record the error instead of exiting.
fn check_syntax_error_handler(mc: &dyn MainControl, t: &LTbl) {
    dbg::start(&["check_syntax_error_handler(self, ...)"]);
    let twidth = term_width();
    let label = "Error:";
    let err_msg = match t.get(&"msg".into()).and_then(LVal::as_str) {
        Some(key) => {
            let key = match key {
                "e_Unable_2_Load" => "e_Unable_2_Load_short",
                "e_Args_Not_Strings" => "e_Args_Not_Strings_short",
                k => k,
            };
            let msg = i18n(key, t).unwrap_or_else(|| "Unknown Error Message".into());
            let args = with_lua(|lua| {
                let s = |x: &str| Value::String(lua.create_string(crate::tools::bytes::encode(x)).expect("Lua string"));
                vec![s("lmoderror"), s(key), s(&msg), Value::Table(ltbl_to_table(lua, t).expect("Lua table"))]
            });
            let r = hook::apply("errWarnMsgHook", &args);
            let msg = r.first().and_then(to_string_opt).unwrap_or(msg);
            build_msg(twidth, &[label, &msg])
        }
        None => {
            let parts: Vec<String> = (1..=tbl_len(t) as i64).filter_map(|i| t.get(&LKey::Int(i)).map(LVal::to_lua_string)).collect();
            let mut a = vec![label];
            a.extend(parts.iter().map(String::as_str));
            build_msg(twidth, &a)
        }
    };
    let s = format!(
        "ModuleName: {}, Fn: {} {err_msg}",
        mc.my_module_full_name().unwrap_or_default(),
        mc.my_file_name().unwrap_or_default()
    );
    dbg::print(&["Setting my_errorMsg to : ", &s, "\n"]);
    MY_ERROR_MSG.with(|m| *m.borrow_mut() = Some(s));
    dbg::fini("check_syntax_error_handler");
}

fn opt(name: &[&str], dest: &str, action: Action, help: &str) -> OptiksOption {
    OptiksOption {
        name: name.iter().map(|s| s.to_string()).collect(),
        dest: dest.into(),
        action,
        default: None,
        help: Some(help.into()),
        type_: OptType::String,
        system: false,
    }
}

/// options(): -D and -T into masterTbl.
fn options(args: &[String]) {
    let mut p = Optiks::new(OptiksArgs {
        usage: Some("Usage: check_module_tree_syntax [options] moduledir ...".into()),
        version: Some("1.0".into()),
        error: Some(err),
        prt: Some(err),
        ..Default::default()
    });
    p.add_option(opt(&["-D"], "debug", Action::Count, "Program tracing written to stderr"));
    p.add_option(opt(&["-T", "--trace"], "trace", Action::StoreTrue, "Tracing"));
    let (opt_tbl, pargs) = p.parse(args);
    // Lua tests optionTbl.trace before it copies optTbl, so -T has no effect here.
    if master_tbl().borrow().trace {
        cosmic::assign("LMOD_TRACING", Some("yes".into()));
    }
    let m = master_tbl();
    let mut m = m.borrow_mut();
    for (k, v) in &opt_tbl {
        m.set(&kstr(k), v);
    }
    m.pargs = pargs;
}

