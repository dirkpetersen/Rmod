//! Port of src/Options.lua.
//!
//! `MasterTbl` is the Lua `masterTbl()`/`optionTbl()` table of src/utils.lua.
//! It holds the lmod options (src/Options.lua), the spider command options
//! (src/spider.in.lua) and the runtime spider stacks (src/Spider.lua).

use crate::lval::{array, LKey, LTbl, LVal};
use crate::tools::cosmic;
use crate::tools::i18n::{i18n, msg_args};
use crate::tools::optiks::{Action, Optiks, OptiksArgs, OptiksOption};
use crate::tools::term_width::term_width;
use crate::var::setenv_posix;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One entry of `optionTbl().moduleStack` (Spider.lua l_loadMe).
// moduleT is owned here: Spider moves the spiderT node in before
// loadModuleFile and writes it back after (Lua shares the table instead).
#[derive(Debug, Clone, Default)]
pub struct ModuleStackEntry {
    pub mpath: String,
    pub sn: String,
    pub full_name: String,
    pub fn_: String,
    pub module_t: LTbl,
}

/// `masterTbl()`: one field per option `dest`, plus pargs and spider state.
#[derive(Debug, Clone, Default)]
pub struct MasterTbl {
    pub pargs: Vec<String>,
    // ---- src/Options.lua ----
    pub cmd_help: bool,
    pub avail_style: String,
    pub rt: bool,
    pub brief: bool,
    /// `-D` count.
    pub debug: i64,
    /// `--debug <lvl>`: Optiks stores a string (lmod.in.lua then uses 1).
    pub dbglvl: Option<String>,
    pub pin_versions: bool,
    pub default_only: bool,
    pub quiet: bool,
    pub expert: bool,
    pub terse: bool,
    pub initial: bool,
    pub latest: bool,
    pub ignore_cache: bool,
    pub novice: bool,
    pub raw_display: bool,
    pub twidth: Option<String>,
    pub version: bool,
    pub regexp: bool,
    pub gitversion: bool,
    pub dumpversion: bool,
    pub dumpname: bool,
    pub check_syntax: bool,
    pub config: bool,
    pub mini_config: bool,
    pub configjson: bool,
    pub report_mt: bool,
    pub report_timer: bool,
    pub force: bool,
    pub redirect: bool,
    pub redirect_off: bool,
    pub show_hidden: bool,
    /// `--spider_timeout`, default 0.0.
    pub timeout: f64,
    pub trace: bool,
    pub no_extensions: bool,
    pub protected_vars: bool,
    pub location: bool,
    pub terse_show_extensions: bool,
    pub cmd_pod: bool,
    /// Set by Options:singleton: help text when `-h` or `help`.
    pub cmd_help_msg: String,
    /// Set by Options:singleton: pod text when `--pod`.
    pub pod: String,
    // ---- src/spider.in.lua ----
    pub output_style: String,
    pub timestamp_fn: Option<String>,
    pub no_recursion: bool,
    pub preload: bool,
    // ---- runtime state of src/Spider.lua ----
    pub module_stack: Vec<ModuleStackEntry>,
    pub dir_stk: Vec<String>,
    pub mpath_map_t: LTbl,
}

thread_local! {
    static MASTER_TBL: Rc<RefCell<MasterTbl>> = Rc::new(RefCell::new(MasterTbl::default()));
    /// LmodWarning texts from the current parse (Optiks `error = LmodWarning`).
    static WARN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Global `Usage()` of lmod.in.lua, used for `--pod`.
    static USAGE_FN: Cell<Option<fn() -> String>> = const { Cell::new(None) };
}

/// `masterTbl()` / `optionTbl()` of src/utils.lua.
pub fn master_tbl() -> Rc<RefCell<MasterTbl>> {
    MASTER_TBL.with(|t| t.clone())
}

/// Register lmod.in.lua's `Usage()` (the `--pod` command overview).
pub fn set_usage_fn(f: fn() -> String) {
    USAGE_FN.with(|u| u.set(Some(f)));
}

fn opt_s(v: &Option<String>) -> Option<LVal> {
    v.clone().map(LVal::Str)
}

fn lua_str(v: &LVal) -> Option<String> {
    match v {
        LVal::Str(s) => Some(s.clone()),
        LVal::Bool(_) | LVal::Tbl(_) => None,
        v => Some(v.to_lua_string()),
    }
}

impl MasterTbl {
    /// (Lua name, value) of every field that is set; Lua nil is left out.
    fn fields(&self) -> Vec<(&'static str, Option<LVal>)> {
        let b = |x: bool| Some(LVal::Bool(x));
        vec![
            ("pargs", Some(LVal::Tbl(array(self.pargs.iter().map(|s| LVal::Str(s.clone())))))),
            ("cmdHelp", b(self.cmd_help)),
            ("availStyle", Some(LVal::Str(self.avail_style.clone()))),
            ("rt", b(self.rt)),
            ("brief", b(self.brief)),
            ("debug", Some(LVal::Int(self.debug))),
            ("dbglvl", opt_s(&self.dbglvl)),
            ("pinVersions", b(self.pin_versions)),
            ("defaultOnly", b(self.default_only)),
            ("quiet", b(self.quiet)),
            ("expert", b(self.expert)),
            ("terse", b(self.terse)),
            ("initial", b(self.initial)),
            ("latest", b(self.latest)),
            ("ignoreCache", b(self.ignore_cache)),
            ("novice", b(self.novice)),
            ("rawDisplay", b(self.raw_display)),
            ("twidth", opt_s(&self.twidth)),
            ("version", b(self.version)),
            ("regexp", b(self.regexp)),
            ("gitversion", b(self.gitversion)),
            ("dumpversion", b(self.dumpversion)),
            ("dumpname", b(self.dumpname)),
            ("checkSyntax", b(self.check_syntax)),
            ("config", b(self.config)),
            ("miniConfig", b(self.mini_config)),
            ("configjson", b(self.configjson)),
            ("reportMT", b(self.report_mt)),
            ("reportTimer", b(self.report_timer)),
            ("force", b(self.force)),
            ("redirect", b(self.redirect)),
            ("redirect_off", b(self.redirect_off)),
            ("show_hidden", b(self.show_hidden)),
            ("timeout", Some(LVal::Num(self.timeout))),
            ("trace", b(self.trace)),
            ("no_extensions", b(self.no_extensions)),
            ("protected_vars", b(self.protected_vars)),
            ("location", b(self.location)),
            ("terseShowExtensions", b(self.terse_show_extensions)),
            ("cmdPod", b(self.cmd_pod)),
            ("cmdHelpMsg", Some(LVal::Str(self.cmd_help_msg.clone()))),
            ("pod", Some(LVal::Str(self.pod.clone()))),
            ("outputStyle", Some(LVal::Str(self.output_style.clone()))),
            ("timestampFn", opt_s(&self.timestamp_fn)),
            ("no_recursion", b(self.no_recursion)),
            ("preload", b(self.preload)),
        ]
    }

    /// Lua view of `masterTbl()` for site Lua (Lua dest names as keys).
    pub fn to_ltbl(&self) -> LTbl {
        self.fields().into_iter().filter_map(|(k, v)| v.map(|v| (LKey::from(k), v))).collect()
    }

    /// Copy one Optiks result value into the field named by its Lua `dest`.
    pub fn set(&mut self, dest: &str, v: &LVal) {
        let b = v.truthy();
        let n = match v {
            LVal::Int(i) => *i as f64,
            LVal::Num(x) => *x,
            LVal::Str(s) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        };
        match dest {
            "cmdHelp" => self.cmd_help = b,
            "availStyle" => self.avail_style = lua_str(v).unwrap_or_default(),
            "rt" => self.rt = b,
            "brief" => self.brief = b,
            "debug" => self.debug = n as i64,
            "dbglvl" => self.dbglvl = lua_str(v),
            "pinVersions" => self.pin_versions = b,
            "defaultOnly" => self.default_only = b,
            "quiet" => self.quiet = b,
            "expert" => self.expert = b,
            "terse" => self.terse = b,
            "initial" => self.initial = b,
            "latest" => self.latest = b,
            "ignoreCache" => self.ignore_cache = b,
            "novice" => self.novice = b,
            "rawDisplay" => self.raw_display = b,
            "twidth" => self.twidth = lua_str(v),
            "version" => self.version = b,
            "regexp" => self.regexp = b,
            "gitversion" => self.gitversion = b,
            "dumpversion" => self.dumpversion = b,
            "dumpname" => self.dumpname = b,
            "checkSyntax" => self.check_syntax = b,
            "config" => self.config = b,
            "miniConfig" => self.mini_config = b,
            "configjson" => self.configjson = b,
            "reportMT" => self.report_mt = b,
            "reportTimer" => self.report_timer = b,
            "force" => self.force = b,
            "redirect" => self.redirect = b,
            "redirect_off" => self.redirect_off = b,
            "show_hidden" => self.show_hidden = b,
            "timeout" => self.timeout = n,
            "trace" => self.trace = b,
            "no_extensions" => self.no_extensions = b,
            "protected_vars" => self.protected_vars = b,
            "location" => self.location = b,
            "terseShowExtensions" => self.terse_show_extensions = b,
            "cmdPod" => self.cmd_pod = b,
            "outputStyle" => self.output_style = lua_str(v).unwrap_or_default(),
            "timestampFn" => self.timestamp_fn = lua_str(v),
            "no_recursion" => self.no_recursion = b,
            "preload" => self.preload = b,
            // Optiks' own -h/--version when not taken by an option.
            _ => {}
        }
    }
}

/// Optiks `error = LmodWarning`: kept and reported after the parse.
fn l_warning(msg: &str) {
    WARN.with(|w| w.borrow_mut().push(msg.to_string()));
}

fn l_nothing(_: i32) {}

fn l_prt(s: &str) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(&crate::tools::bytes::encode(&s));
}

/// (names, dest, action, i18n key or "=literal" help) in Options.lua order.
const OPTS: &[(&[&str], &str, Action, &str)] = &[
    (&["-h", "-?", "-H", "--help"], "cmdHelp", Action::StoreTrue, "help_hlp"),
    (&["-s", "--style"], "availStyle", Action::Store, "style_hlp"),
    (&["--regression_testing"], "rt", Action::StoreTrue, "rt_hlp"),
    (&["-b", "--brief"], "brief", Action::StoreTrue, "=brief listing with only user specified modules"),
    (&["-D"], "debug", Action::Count, "dbg_hlp"),
    (&["--debug"], "dbglvl", Action::Store, "dbg_hlp2"),
    (&["--pin_versions"], "pinVersions", Action::StoreTrue, "pin_hlp"),
    (&["-d", "--default"], "defaultOnly", Action::StoreTrue, "avail_hlp"),
    (&["-q", "--quiet"], "quiet", Action::StoreTrue, "quiet_hlp"),
    (&["--expert"], "expert", Action::StoreTrue, "exprt_hlp"),
    (&["-t", "--terse"], "terse", Action::StoreTrue, "terse_hlp"),
    (&["--initial_load"], "initial", Action::StoreTrue, "initL_hlp"),
    (&["--latest"], "latest", Action::StoreTrue, "latest_H"),
    (&["-I", "--ignore_cache"], "ignoreCache", Action::StoreTrue, "cache_hlp"),
    (&["--novice"], "novice", Action::StoreTrue, "novice_H"),
    (&["--raw"], "rawDisplay", Action::StoreTrue, "raw_hlp"),
    (&["-w", "--width"], "twidth", Action::Store, "width_hlp"),
    (&["-v", "--version"], "version", Action::StoreTrue, "v_hlp"),
    (&["-r", "--regexp"], "regexp", Action::StoreTrue, "rexp_hlp"),
    (&["--gitversion"], "gitversion", Action::StoreTrue, "gitV_hlp"),
    (&["--dumpversion"], "dumpversion", Action::StoreTrue, "dumpV_hlp"),
    (&["--dumpname"], "dumpname", Action::StoreTrue, "dumpN_hlp"),
    (&["--check_syntax", "--checkSyntax"], "checkSyntax", Action::StoreTrue, "chkSyn_H"),
    (&["--config"], "config", Action::StoreTrue, "config_H"),
    (&["--miniConfig"], "miniConfig", Action::StoreTrue, "miniConfig_H"),
    (&["--config_json"], "configjson", Action::StoreTrue, "jcnfig_H"),
    (&["--mt"], "reportMT", Action::StoreTrue, "MT_hlp"),
    (&["--timer"], "reportTimer", Action::StoreTrue, "timer_hlp"),
    (&["-f", "--force"], "force", Action::StoreTrue, "force_hlp"),
    (&["--redirect"], "redirect", Action::StoreTrue, "redirect_H"),
    (&["--no_redirect"], "redirect_off", Action::StoreTrue, "nrdirect_H"),
    (&["--show_hidden", "-A", "--all"], "show_hidden", Action::StoreTrue, "hidden_H"),
    (&["--spider_timeout"], "timeout", Action::Store, "spdrT_H"),
    (&["-T", "--trace"], "trace", Action::StoreTrue, "trace_H"),
    (&["--nx", "--no_extensions"], "no_extensions", Action::StoreTrue, "nx_H"),
    (&["--protected_vars"], "protected_vars", Action::StoreTrue, "protectedV_H"),
    (&["--loc", "--location"], "location", Action::StoreTrue, "location_H"),
    (&["--terse_show_extensions"], "terseShowExtensions", Action::StoreTrue, "terseShowExt_H"),
    (&["--pod"], "cmdPod", Action::StoreTrue, "pod_H"),
];

/// The parse part of `Options:singleton`: returns the table Lua copies into
/// `optionTbl()` (option dests, pargs, cmdHelpMsg, pod) and the LmodWarning texts.
/// `avail_style` is LMOD_AVAIL_STYLE; `term_width` is TermWidth().
pub fn parse(
    prog_name: &str,
    usage: &str,
    description: &str,
    args: &[String],
    env_arg: Option<&str>,
    avail_style: &str,
    term_width: usize,
    usage_fn: &dyn Fn() -> String,
) -> (LTbl, Vec<String>) {
    WARN.with(|w| w.borrow_mut().clear());
    let mut p = Optiks::new(OptiksArgs {
        usage: Some(usage.to_string()),
        prog_name: Some(prog_name.to_string()),
        env_arg: env_arg.map(str::to_string),
        descript: description.to_string(),
        error: Some(l_warning),
        exit: Some(l_nothing),
        prt: Some(l_prt),
        ..Default::default()
    });

    let mut style_a = Vec::new();
    let mut default_style = "system".to_string();
    for (icnt, my_style) in crate::tools::string_utils::split(avail_style, ":").into_iter().enumerate() {
        let mut s = my_style;
        if s.len() >= 2 && s.starts_with('<') && s.ends_with('>') {
            s = s[1..s.len() - 1].to_string();
            default_style = s.clone();
        } else if icnt == 0 {
            default_style = s.clone();
        }
        style_a.push(s);
    }

    for (names, dest, action, help) in OPTS {
        let help = match (*dest, help.strip_prefix('=')) {
            (_, Some(lit)) => lit.to_string(),
            ("availStyle", _) => i18n(help, &msg_args(&[("styleA", style_a.join(" ").into()), ("default", default_style.clone().into())])).unwrap_or_default(),
            _ => i18n(help, &LTbl::new()).unwrap_or_default(),
        };
        let mut o = OptiksOption::new(names, dest, *action, Some(&help));
        match *dest {
            "availStyle" => o.default = Some(LVal::Str(default_style.clone())),
            "timeout" => o.default = Some(LVal::Num(0.0)),
            _ => {}
        }
        p.add_option(o);
    }

    let (mut opt_tbl, pargs) = p.parse(args);
    let help = opt_tbl.get(&LKey::from("cmdHelp")).is_some_and(LVal::truthy);
    let cmd_help_msg = if help || pargs.first().map(String::as_str) == Some("help") { p.build_help_msg_w(term_width) } else { String::new() };
    let pod = if opt_tbl.get(&LKey::from("cmdPod")).is_some_and(LVal::truthy) {
        let a = [
            p.build_man_pod(), "\n".into(), "=head1 COMMAND OVERVIEW\n".into(), usage_fn(), "\n".into(),
            "=head1 AUTHOR\n\n".into(), "Robert McLay mclay@tacc.utexas.edu".into(),
        ];
        a.join("\n")
    } else {
        String::new()
    };
    opt_tbl.insert("pargs".into(), LVal::Tbl(array(pargs.into_iter().map(LVal::Str))));
    opt_tbl.insert("cmdHelpMsg".into(), LVal::Str(cmd_help_msg));
    opt_tbl.insert("pod".into(), LVal::Str(pod));
    (opt_tbl, WARN.with(|w| std::mem::take(&mut *w.borrow_mut())))
}

/// `Options:singleton(progName, usage, description)`: parse the command
/// line (and LMOD_OPTIONS) into `master_tbl()` and apply side effects.
pub fn singleton(prog_name: &str, usage: &str, description: &str, args: &[String]) {
    let env_arg = crate::tools::bytes::var("LMOD_OPTIONS").ok();
    let style = cosmic::value("LMOD_AVAIL_STYLE").unwrap_or_else(|| "system".into());
    let usage_fn = USAGE_FN.with(|u| u.get());
    let (opt_tbl, warn) = parse(prog_name, usage, description, args, env_arg.as_deref(), &style, term_width(), &|| {
        usage_fn.map(|f| f()).unwrap_or_default()
    });
    for w in warn {
        crate::main_control::mcp().warning(&array([LVal::Str(w)]));
    }

    let mt = master_tbl();
    {
        let mut m = mt.borrow_mut();
        for (k, v) in &opt_tbl {
            let LKey::Str(k) = k else { continue };
            match k.as_str() {
                "pargs" => m.pargs = v.as_tbl().map(|t| t.values().filter_map(lua_str).collect()).unwrap_or_default(),
                "cmdHelpMsg" => m.cmd_help_msg = lua_str(v).unwrap_or_default(),
                "pod" => m.pod = lua_str(v).unwrap_or_default(),
                _ => m.set(k, v),
            }
        }
    }
    let m = mt.borrow().clone();

    if m.trace {
        cosmic::assign("LMOD_TRACING", Some("yes".into()));
    }
    if let Some(w) = &m.twidth {
        setenv_posix("LMOD_TERM_WIDTH", Some(w));
    }
    if m.novice {
        setenv_posix("LMOD_EXPERT", None);
        setenv_posix("LMOD_QUIET", None);
    }
    if m.expert {
        setenv_posix("LMOD_EXPERT", Some("1"));
        setenv_posix("LMOD_QUIET", Some("1"));
    }
    if m.quiet {
        setenv_posix("LMOD_QUIET", Some("1"));
    }
    if m.redirect {
        cosmic::assign("LMOD_REDIRECT", Some("yes".into()));
    }
    if m.redirect_off {
        cosmic::assign("LMOD_REDIRECT", Some("no".into()));
    }
    if m.pin_versions {
        cosmic::assign("LMOD_PIN_VERSIONS", Some("yes".into()));
    }
    if m.ignore_cache {
        cosmic::assign("LMOD_IGNORE_CACHE", Some("yes".into()));
    }
    if m.no_extensions {
        cosmic::assign("LMOD_AVAIL_EXTENSIONS", Some("no".into()));
    }
    if m.show_hidden {
        cosmic::assign("LMOD_SHOW_HIDDEN", Some("all".into()));
    }
    if m.protected_vars {
        crate::var::Var::build_protected_vars_t();
    }
}
