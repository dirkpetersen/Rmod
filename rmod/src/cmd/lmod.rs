//! Port of src/lmod.in.lua.

use crate::cmdfuncs as cf;
use crate::colorize::colorize;
use crate::configuration::Configuration;
use crate::exec::Exec;
use crate::frame_stk::FrameStk;
use crate::hook::HookArray;
use crate::hub::{hook_ltbl, Hub};
use crate::lval::LVal;
use crate::main_control::{self as mc, mcp, set_mcp, set_MCP, set_MCPQ};
use crate::mt::MT;
use crate::options::master_tbl;
use crate::shells::base_shell::{self, shell};
use crate::timer::Timer;
use crate::tools::banner::Banner;
use crate::tools::beautiful_tbl::{BeautifulTbl, BeautifulTblArgs};
use crate::tools::dbg;
use crate::tools::i18n::i18n;
use crate::tools::term_width::term_width;
use crate::utils::{self, epoch};
use crate::var::Var;
use crate::version;
use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

/// `version()`: the banner printed by `--version` and `--config`.
pub fn version() -> String {
    format!("\nModules based on Lua: Version {}\n    https://lmod.readthedocs.io\n\n", version::name())
}

thread_local! {
    static S_USAGE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `Usage()`: the lmod usage message (built once).
pub fn usage() -> String {
    if let Some(s) = S_USAGE.with(|u| u.borrow().clone()) {
        return s;
    }
    let i = |k: &str| i18n(k, &Default::default()).unwrap_or_default();
    let web_br = colorize(Some("red"), "https://lmod.readthedocs.io/en/latest/075_bug_reporting.html");
    let r = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let r3 = |a: &str, b: &str, k: &str| vec![a.to_string(), b.to_string(), i(k)];
    let a: Vec<Vec<String>> = vec![
        vec![i("usage_cmdline")],
        r(&[""]),
        vec![i("help_title")],
        r3("  help", "", "help1"),
        r3("  help", "module [...]", "help2"),
        r(&[""]),
        vec![i("load_title")],
        r3("  load | add", "module [...]", "load1"),
        r3("  try-load | try-add", "module [...]", "load2"),
        r3("  del | unload", "module [...]", "load3"),
        r3("  swap | sw | switch", "m1 m2", "load4"),
        r3("  purge", "", "load5"),
        r3("  refresh", "", "load6"),
        r3("  update", "", "load7"),
        r(&[""]),
        vec![i("list_title")],
        r3("  list", "", "list1"),
        r3("  list", "s1 s2 ...", "list2"),
        r3("  avail | av", "", "list3"),
        r3("  avail | av", "string", "list4"),
        r(&["  category | cat", "", "List all categories"]),
        r(&["  category | cat", "s1 s2 ...", "List all categories that match the pattern and display their modules"]),
        r3("  overview | ov", "", "ov1"),
        r3("  overview | ov", "string", "ov2"),
        r3("  spider", "", "list5"),
        r3("  spider", "module", "list6"),
        r3("  spider", "string", "list7"),
        r3("  spider", "name/version", "list8"),
        r3("  whatis", "module", "list9"),
        r3("  keyword | key", "string", "list10"),
        r(&[""]),
        vec![i("srch_title")],
        vec![i("srch0")],
        r(&["  "]),
        r(&[""]),
        r3("  -r spider ", "'^p'", "srch1"),
        r3("  -r spider ", "mpi", "srch2"),
        r3("  -r spider ", "'mpi$", "srch3"),
        r(&[""]),
        vec![i("collctn_title")],
        r3("  save | s", "", "collctn1"),
        r3("  save | s", "name", "collctn2"),
        r3("  reset", "", "collctn3"),
        r3("  restore | r", "", "collctn4"),
        r3("  restore | r", "name", "collctn5"),
        r3("  restore", "system", "collctn6"),
        r3("  savelist", "", "collctn7"),
        r3("  describe | mcc", "name", "collctn8"),
        r3("  disable", "name", "collctn9"),
        r(&[""]),
        vec![i("depr_title")],
        r3("  getdefault", "[name]", "depr1"),
        r3("", "", "depr2"),
        r3("  setdefault", "[name]", "depr3"),
        r3("", "", "depr4"),
        r(&[""]),
        vec![i("misc_title")],
        r3("  is-loaded", "modulefile", "misc_isLoaded"),
        r3("  is-avail", "modulefile", "misc_isAvail"),
        r3("  show", "modulefile", "misc1"),
        r3("  use [-a]", "path", "misc2"),
        r3("  unuse", "path", "misc3"),
        r3("  tablelist", "", "misc4"),
        r(&[""]),
        vec![i("env_title")],
        r3("  LMOD_COLORIZE", "", "env1"),
        r(&[""]),
        r(&[""]),
        vec![i("web_sites")],
        r(&[""]),
        r(&["  Documentation:    https://lmod.readthedocs.org"]),
        r(&["  GitHub:           https://github.com/TACC/Lmod"]),
        r(&["  SourceForge:      https://lmod.sf.net"]),
        r(&["  TACC Homepage:    https://www.tacc.utexas.edu/research-development/tacc-projects/lmod"]),
        r(&[""]),
        vec![i("rpt_bug") + &web_br],
    ];
    let _ = Banner::singleton().borrow_mut().border(2);
    let bt = BeautifulTbl::new(BeautifulTblArgs {
        tbl: a,
        column: term_width() - 1,
        color_len: true,
        wrapped: true,
        ..Default::default()
    });
    let s = bt.build_tbl();
    S_USAGE.with(|u| *u.borrow_mut() = Some(s.clone()));
    s
}

/// One `lmodCmdA` action: (code name, checkMPATH, cmd).
type CmdFn = fn(&[String]);
struct CmdT {
    name: &'static str,
    check_mpath: bool,
    cmd: CmdFn,
}

macro_rules! cmd_t {
    ($name:literal, $ck:expr, $f:path) => {
        CmdT { name: $name, check_mpath: $ck, cmd: $f }
    };
}

const AVAIL: CmdT = cmd_t!("cmdfuncs.lua:(Avail)         avail", false, cf::avail);
const GD: CmdT = cmd_t!("cmdfuncs.lua:(GetDefault)    getDefault", false, cf::get_default);
const HELP: CmdT = cmd_t!("cmdfuncs.lua:(Help)          help", false, cf::help);
const KEYWORD: CmdT = cmd_t!("cmdfuncs.lua:(Keyword)       keyword", false, cf::keyword);
const LIST: CmdT = cmd_t!("cmdfuncs.lua:(List)          list", false, cf::list);
const LOAD: CmdT = cmd_t!("cmdfuncs.lua:(Load_Usr)      load", true, cf::load_usr);
const MC: CmdT = cmd_t!("cmdfuncs.lua:(CollectionLst) describe", false, cf::collection_lst);
const PURGE: CmdT = cmd_t!("cmdfuncs.lua:(Purge_Usr)     purge", true, cf::purge_usr);
const OVERVIEW: CmdT = cmd_t!("cmdfuncs.lua:(Overview)      overview", false, cf::overview);
const REFRESH: CmdT = cmd_t!("cmdfuncs.lua:(Refresh)       refresh", false, cf::refresh);
const RESET: CmdT = cmd_t!("cmdfuncs.lua:(Reset)         reset", true, cf::reset);
const RESTORE: CmdT = cmd_t!("cmdfuncs.lua:(Restore)       restore", false, cf::restore);
const SAVE: CmdT = cmd_t!("cmdfuncs.lua:(Save)          save", false, cf::save);
const SAVELIST: CmdT = cmd_t!("cmdfuncs.lua:(SaveList)      savelist", false, cf::save_list);
const SEARCH: CmdT = cmd_t!("cmdfuncs.lua:(SearchCmd)     search", false, cf::search_cmd);
const SHOW: CmdT = cmd_t!("cmdfuncs.lua:(Show)          show", false, cf::show);
const SPIDER: CmdT = cmd_t!("cmdfuncs.lua:(SpiderCmd)     spider", true, cf::spider_cmd);
const SWAP: CmdT = cmd_t!("cmdfuncs.lua:(Swap)          swap", true, cf::swap);
const TBL_LST: CmdT = cmd_t!("cmdfuncs.lua:(TableList)     tablelist", false, cf::table_list);
const TRY_ADD: CmdT = cmd_t!("cmdfuncs.lua:(Load_Try)      try-add", true, cf::load_try);
const UNLOAD: CmdT = cmd_t!("cmdfuncs.lua:(Unload)        unload", true, cf::un_load);
const UNUSE: CmdT = cmd_t!("cmdfuncs.lua:(UnUse)         unuse", true, cf::un_use);
const UPDATE: CmdT = cmd_t!("cmdfuncs.lua:(Update)        update", true, cf::update);
const USE: CmdT = cmd_t!("cmdfuncs.lua:(Use)           use", true, cf::use_);
const DISABLE: CmdT = cmd_t!("cmdfuncs.lua:(Disable)       disable", false, cf::disable);
const WHATIS: CmdT = cmd_t!("cmdfuncs.lua:(Whatis)        whatis", false, cf::whatis);
const IS_LOADED: CmdT = cmd_t!("cmdfuncs.lua:(IsLoaded)      isLoaded", false, cf::is_loaded);
const IS_AVAIL: CmdT = cmd_t!("cmdfuncs.lua:(IsAvail)       isAvail", false, cf::is_avail);
const CATEGORY: CmdT = cmd_t!("cmdfuncs.lua:(Category)      category", true, cf::category);
const LAST_ERR: CmdT = cmd_t!("cmdfuncs.lua:(LastErr)       lastError", false, cf::last_error);

/// `lmodCmdA`: (cmd, min chars, action). Order matters: first match wins.
const LMOD_CMD_A: &[(&str, usize, &CmdT)] = &[
    ("add", 2, &LOAD),
    ("avail", 2, &AVAIL),
    ("category", 3, &CATEGORY),
    ("delete", 3, &UNLOAD),
    ("describe", 3, &MC),
    ("disable", 4, &DISABLE),
    ("display", 3, &SHOW),
    ("erase", 3, &UNLOAD),
    ("gd", 2, &GD),
    ("getdefault", 4, &GD),
    ("help", 1, &HELP),
    ("isAvail", 3, &IS_AVAIL),
    ("isavail", 3, &IS_AVAIL),
    ("is_avail", 4, &IS_AVAIL),
    ("is-avail", 4, &IS_AVAIL),
    ("isLoaded", 3, &IS_LOADED),
    ("isloaded", 3, &IS_LOADED),
    ("is_loaded", 4, &IS_LOADED),
    ("is-loaded", 4, &IS_LOADED),
    ("keyword", 1, &KEYWORD),
    ("last-error", 4, &LAST_ERR),
    ("last_error", 4, &LAST_ERR),
    ("ld", 2, &SAVELIST),
    ("listdefaults", 5, &SAVELIST),
    ("load", 2, &LOAD),
    ("list", 1, &LIST),
    ("mcc", 2, &MC),
    ("overview", 2, &OVERVIEW),
    ("purge", 2, &PURGE),
    ("refresh", 4, &REFRESH),
    ("reload", 3, &UPDATE),
    ("remove", 3, &UNLOAD),
    ("reset", 4, &RESET),
    ("rm", 2, &UNLOAD),
    ("restore", 1, &RESTORE),
    ("savelist", 5, &SAVELIST),
    ("sd", 2, &SAVE),
    ("search", 3, &SEARCH),
    ("setdefault", 4, &SAVE),
    ("show", 2, &SHOW),
    ("sl", 2, &SAVELIST),
    ("spider", 2, &SPIDER),
    ("swap", 2, &SWAP),
    ("switch", 2, &SWAP),
    ("save", 1, &SAVE),
    ("tablelist", 5, &TBL_LST),
    ("try-load", 5, &TRY_ADD),
    ("try-add", 5, &TRY_ADD),
    ("try_load", 5, &TRY_ADD),
    ("try_add", 5, &TRY_ADD),
    ("tryload", 4, &TRY_ADD),
    ("tryadd", 4, &TRY_ADD),
    ("try", 3, &TRY_ADD),
    ("unload", 3, &UNLOAD),
    ("unuse", 3, &UNUSE),
    ("update", 2, &UPDATE),
    ("use", 3, &USE),
    ("whatis", 1, &WHATIS),
];

/// Find the command: `userCmd:find(v.cmd:sub(1,uLen),1,true) == 1 and uLen >= v.min`.
fn find_cmd(user_cmd: &str) -> Option<(&'static str, &'static CmdT)> {
    let u_len = user_cmd.len();
    LMOD_CMD_A
        .iter()
        .find(|(cmd, min, _)| u_len >= *min && user_cmd.starts_with(&cmd[..u_len.min(cmd.len())]))
        .map(|(cmd, _, t)| (*cmd, *t))
}

fn err_write(s: &str) {
    let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(s));
}

/// `os.exit(0)` after the info options.
fn exit0() -> ! {
    utils::os_exit(0)
}

/// Lmod main: `rmod lmod <shell> [options] <sub-command> [args]`.
pub fn main(args: Vec<String>) -> i32 {
    if std::env::var_os("LMOD_RTM_TESTING").is_some() {
        return 0;
    }
    crate::my_globals::init_cosmic();
    let t1 = epoch();
    let mut args = args;

    // Get shell name from 1st argument.
    let (mut shell_nm, success) = utils::dynamic_shell(args.first().map_or("", String::as_str));
    if success {
        args.remove(0);
    } else {
        shell_nm = "bash".into();
    }
    base_shell::set_shell(base_shell::build(&shell_nm));

    set_MCP(mc::build("load", None));
    set_MCPQ(mc::build("quiet", None));
    set_mcp(mc::build("load", None));

    // initialize lmod with SitePackage and /etc/lmod/lmod_config.lua
    utils::initialize_lmod();
    dbg::set_prefix(&colorize(Some("red"), "Lmod"));

    let cmd_line_usage = "module [options] sub-command [args ...]";
    let description = "This tool allow a user to control their environment by load and unloading modulefiles.  See https://lmod.readthedocs.org for more details.";
    crate::options::set_usage_fn(usage);
    crate::options::singleton("module", cmd_line_usage, description, &args);
    let user_cmd = {
        let o = master_tbl();
        let mut o = o.borrow_mut();
        if o.pargs.is_empty() {
            None
        } else {
            Some(o.pargs.remove(0))
        }
    };

    let o = master_tbl().borrow().clone();
    if std::env::var_os("LMOD_DEBUG").is_some() || o.debug > 0 || o.dbglvl.is_some() {
        err_write(&Configuration::singleton().borrow().report(false));
        dbg::activate_debug(o.debug.max(1), None);
    }

    if dbg::active() {
        dbg::start(&["lmod(", &args.join(" "), ")"]);
        dbg::print(&["Date: ", &crate::tools::file_ops::os_date(), "\n"]);
        dbg::print(&["Lmod Version: ", &version::name(), "\n"]);
        dbg::print(&["LOADEDMODULES: ", &crate::tools::bytes::var("LOADEDMODULES").unwrap_or_else(|_| "nil".into()), "\n"]);
        dbg::print(&["shellNm: ", &shell_nm, ", Shell:name(): ", &shell().name(), "\n"]);
    }

    if o.dumpversion {
        shell().echo(&[version::tag()]);
        exit0();
    }
    if o.dumpname {
        shell().echo(&["Lmod\n"]);
        exit0();
    }

    if crate::tools::cosmic::value("LMOD_TRACING").as_deref() == Some("yes") {
        utils::tracing_msg(&["Lmod version: ", &version::name(), "\n", "running: module ", &args.join(" ")]);
    }

    if o.gitversion {
        let git_v = version::git();
        let git_v = if git_v.is_empty() {
            version::tag().to_string()
        } else {
            crate::tools::lua_pattern::match1(&git_v, "%((.*)%)").unwrap_or_default()
        };
        err_write(&format!("{git_v}\n"));
        exit0();
    }
    if o.version {
        err_write(&version());
        exit0();
    }
    if o.config || o.mini_config {
        let s = version() + &Configuration::singleton().borrow().report(!o.config);
        crate::pager::pager(&mut std::io::stderr(), &s);
        exit0();
    }
    if o.configjson {
        err_write(&format!("{}\n", Configuration::singleton().borrow().report_json()));
        exit0();
    }

    // Search for command, quit if command is unknown.
    let found = user_cmd.as_deref().and_then(find_cmd);
    let cmd_name = found.map(|(n, _)| n);
    hook_ltbl("startup", &[cmd_name.map_or(LVal::Bool(false), LVal::from)]);

    let check_mpath = found.is_some_and(|(_, t)| t.check_mpath);
    dbg::print(&["Calling Hub:singleton(checkMPATH) w checkMPATH: ", &check_mpath.to_string(), "\n"]);
    Hub::singleton_safe(check_mpath);

    if o.check_syntax {
        set_MCP(mc::build("checkSyntax", None));
        set_MCPQ(mc::build("checkSyntax", None));
        set_mcp(mc::build("checkSyntax", None));
        utils::set_syntax_mode(true);
        shell().set_active(false);
    }
    if o.cmd_help {
        cf::help(&[]);
        exit0();
    }
    if o.cmd_pod {
        err_write(&format!("{}\n", o.pod));
        exit0();
    }
    if o.report_mt {
        let mt = FrameStk::singleton().borrow().mt();
        err_write(&format!("{}\n", mt.borrow().serialize_tbl(true)));
        exit0();
    }

    let Some((_, cmd_t)) = found else {
        crate::modfuncs::lmod_error_exit(Some(&format!("{}{}\n", version(), usage())));
    };

    // Do the work of Lmod.
    dbg::print(&["cmd name: ", cmd_t.name, "\n"]);
    let cmd_t0 = epoch();
    Timer::singleton().borrow_mut().delta_t("pre_cmd", cmd_t0 - t1);
    let pargs = master_tbl().borrow().pargs.clone();
    (cmd_t.cmd)(&pargs);
    let cmd_t1 = epoch();
    Timer::singleton().borrow_mut().delta_t("run_cmd", cmd_t1 - cmd_t0);

    // The frameStk can be cleared during commands, so fetch mt again.
    let fstk = FrameStk::singleton();
    let mt = fstk.borrow().mt();

    // Report any admin messages associated with loads.
    mc::report_admin_msgs();
    // Report any missing dependent modules.
    mc::perform_dependency_ck(&*mcp());
    // Report any changes (worth reporting from original MT).
    if !utils::quiet() {
        mt.borrow().report_changes();
    }

    // Convert MT into the variable _ModuleTable_.
    let var_t = fstk.borrow().var_t();
    let n = MT::name();
    let mut v = Var::new(n, None, false, None);
    v.set(Some(&mt.borrow().serialize_tbl(false)));
    var_t.borrow_mut().insert(n.to_string(), v);

    // Clear the Lmod last error var if it had a value.
    let n = utils::last_error_var_name();
    if std::env::var_os(n).is_some() {
        let mut v = Var::new(n, None, false, None);
        v.set(None);
        var_t.borrow_mut().insert(n.to_string(), v);
    }

    // LOADEDMODULES and _LMFILES_.
    let (status, loadedmodules, lmfiles) = mt.borrow().extract_modules_files();
    if status {
        for (k, val) in [("LOADEDMODULES", loadedmodules), ("_LMFILES_", lmfiles)] {
            let mut v = Var::new(k, None, false, None);
            v.set(val.as_deref());
            var_t.borrow_mut().insert(k.to_string(), v);
        }
    }
    if let Some(p) = var_t.borrow().get("PATH") {
        p.prt("");
    }

    hook_ltbl("finalize", &[cmd_name.map_or(LVal::Bool(false), LVal::from)]);
    let exit_hooks = HookArray::exit_hook_a();
    exit_hooks.borrow().apply();
    dbg::fini("lmod");

    // Output all newly created path and variables.
    let expand_t1 = epoch();
    let shell_var_t: base_shell::VarT =
        var_t.borrow().iter().map(|(k, v)| (k.clone(), Rc::new(RefCell::new(v.clone())))).collect();
    shell().expand(&shell_var_t);
    Timer::singleton().borrow_mut().delta_t("shell:expand", epoch() - expand_t1);

    // Expand any execute{} cmds.
    if shell().real_shell() {
        Exec::singleton().borrow().expand();
    }

    let t2 = epoch();
    Timer::singleton().borrow_mut().delta_t("post_cmd", t2 - cmd_t1);
    Timer::singleton().borrow_mut().delta_t("main", t2 - t1);
    if o.report_timer {
        err_write(&format!("\n{}\n\n", Timer::singleton().borrow().report()));
    }

    if utils::get_status_flag() {
        crate::modfuncs::lmod_error_exit(None);
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    0
}

#[cfg(test)]
mod tests {
    use super::find_cmd;

    #[test]
    fn command_prefixes() {
        assert_eq!(find_cmd("av").map(|c| c.0), Some("avail"));
        assert!(find_cmd("a").is_none()); // "add" needs 2 chars
        assert_eq!(find_cmd("li").map(|c| c.0), Some("list"));
        assert_eq!(find_cmd("loadx").map(|c| c.0), Some("load"));
        assert_eq!(find_cmd("sw").map(|c| c.0), Some("swap"));
        assert_eq!(find_cmd("try").map(|c| c.0), Some("try"));
        assert_eq!(find_cmd("is-loaded").map(|c| c.0), Some("is-loaded"));
        assert_eq!(find_cmd("r").map(|c| c.0), Some("restore"));
        assert!(find_cmd("xyz").is_none());
    }
}
