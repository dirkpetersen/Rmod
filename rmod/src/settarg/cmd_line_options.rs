//! Port of settarg/CmdLineOptions.lua and the `optionTbl()` global of settarg/settarg_cmd.in.lua.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// settarg `optionTbl()`: command line options plus the merged settarg_rc config.
#[derive(Clone, Debug, Default)]
pub struct OptionTbl {
    /// execDir: dir of settarg_cmd (default settarg_rc.lua location).
    pub exec_dir: String,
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

    // ---- set by BuildTarget l_readDotFiles ----
    /// TargPathLoc: "first", "last" or "empty".
    pub targ_path_loc: String,
    /// HostTbl: hostname parts to keep (1-based indices as strings/numbers).
    pub host_tbl: Vec<String>,
    pub title_tbl: BTreeMap<String, String>,
    /// BuildScenarioTbl: host/mach name -> scenario.
    pub build_scenario_tbl: BTreeMap<String, String>,
    /// stringKindTbl: value -> set of kinds.
    pub string_kind_tbl: BTreeMap<String, BTreeMap<String, bool>>,
    /// ModuleTbl: kind -> list of module names.
    pub module_tbl: BTreeMap<String, Vec<String>>,
    pub target_list: Vec<String>,
    pub family_tbl: BTreeMap<String, i64>,
    pub settarg_dir_tmpl: Vec<String>,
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
pub fn options(_args: &[String]) {
    todo!("CmdLineOptions.lua:options")
}
