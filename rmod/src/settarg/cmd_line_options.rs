//! Port of settarg/CmdLineOptions.lua and the `optionTbl()` global of settarg/settarg_cmd.in.lua.

use crate::lval::{LKey, LTbl, LVal};
use crate::tools::optiks::{Action, Optiks, OptiksArgs, OptiksOption};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// settarg `optionTbl()`: command line options plus the merged settarg_rc config.
#[derive(Clone, Debug, Default)]
pub struct OptionTbl {
    pub cmd_help: bool,
    pub cmd_help_msg: String,
    pub version: bool,
    pub shell: String,
    pub debug: bool,
    pub target: Option<String>,
    pub purge_flag: bool,
    pub destroy_flag: bool,
    pub report: bool,
    pub stt: bool,
    /// remOptions (-r, repeatable).
    pub rem_options: Vec<String>,
    pub no_cpu_model: bool,
    pub generic_arch: bool,
    pub no_grouping: bool,
    pub pargs: Vec<String>,

    // ---- set by BuildTarget l_readDotFiles (Lua tables, kept for --report) ----
    /// TargPathLoc: "first", "last" or "empty" (None: unset).
    pub targ_path_loc: Option<String>,
    pub host_tbl: LTbl,
    pub title_tbl: LTbl,
    pub build_scenario_tbl: LTbl,
    /// stringKindTbl: value -> set of kinds.
    pub string_kind_tbl: BTreeMap<String, BTreeSet<String>>,
    pub module_tbl: LTbl,
    pub target_list: Vec<String>,
    /// familyTbl: kinds that also get TARG_<KIND>_FAMILY.
    pub family_tbl: BTreeSet<String>,
    pub settarg_dir_tmpl: LTbl,
    /// SttgConfFnA: config files read.
    pub sttg_conf_fn_a: Vec<String>,
    /// envVarsTbl: output vars; None means unset.
    pub env_vars_tbl: BTreeMap<String, Option<String>>,
}

thread_local! {
    static OPTION_TBL: Rc<RefCell<OptionTbl>> = Rc::new(RefCell::new(OptionTbl::default()));
}

/// settarg global optionTbl()
pub fn option_tbl() -> Rc<RefCell<OptionTbl>> {
    OPTION_TBL.with(|t| t.clone())
}

/// CmdLineOptions:options(): parse args into option_tbl().
pub fn options(args: &[String]) {
    let mut p = Optiks::new(OptiksArgs {
        usage: Some("settarg [options] [dbg|opt|...] [anything_else]".into()),
        prog_name: Some("settarg".into()),
        descript: "Dynamically set environment variables".into(),
        ..Default::default()
    });
    let opts: [(&[&str], &str, Action, Option<&str>); 13] = [
        (&["-h", "-?", "--help"], "cmdHelp", Action::StoreTrue, Some("This help message")),
        (&["-v", "--version"], "version", Action::StoreTrue, Some("Print version info and quit")),
        (&["-s", "--shell"], "shell", Action::Store, None),
        (&["-D", "--debug"], "debug", Action::StoreTrue, None),
        (&["-t", "--target"], "target", Action::Store, None),
        (&["-p", "--purge"], "purgeFlag", Action::StoreTrue, Some("purge all extra fields")),
        (&["--destroy"], "destroyFlag", Action::StoreTrue, Some("Obliterate all settarg environment variables")),
        (&["--report"], "report", Action::StoreTrue, Some("Report the settarg configuration table ")),
        (&["--stt"], "stt", Action::StoreTrue, Some("Report the settarg table in the environment")),
        (&["-r", "--remove"], "remOptions", Action::Append, None),
        (&["--no_cpu_model"], "noCpuModel", Action::StoreTrue, None),
        (&["--generic_arch"], "genericArch", Action::StoreTrue, None),
        (&["--no_grouping"], "noGrouping", Action::StoreTrue, None),
    ];
    for (names, dest, action, help) in opts {
        let mut o = OptiksOption::new(names, dest, action, help);
        if dest == "shell" {
            o.default = Some("bash".into());
        }
        p.add_option(o);
    }
    let (t, pargs) = p.parse(args);
    let flag = |d: &str| t.get(&LKey::from(d)).is_some_and(LVal::truthy);
    let get = |d: &str| t.get(&LKey::from(d)).and_then(LVal::as_str).map(str::to_string);
    let o = option_tbl();
    let mut o = o.borrow_mut();
    o.cmd_help = flag("cmdHelp");
    o.version = flag("version");
    o.debug = flag("debug");
    o.target = get("target");
    o.purge_flag = flag("purgeFlag");
    o.destroy_flag = flag("destroyFlag");
    o.report = flag("report");
    o.stt = flag("stt");
    o.no_cpu_model = flag("noCpuModel");
    o.generic_arch = flag("genericArch");
    o.no_grouping = flag("noGrouping");
    o.rem_options = t
        .get(&LKey::from("remOptions"))
        .and_then(LVal::as_tbl)
        .map(|a| a.values().filter_map(LVal::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let help = o.cmd_help || pargs.first().map(String::as_str) == Some("help");
    o.cmd_help_msg = if help { p.build_help_msg() } else { String::new() };
    let shell = get("shell").unwrap_or_else(|| "bash".into());
    o.shell = shell.rsplit('/').next().unwrap_or("").to_string();
    o.pargs = pargs;
}
