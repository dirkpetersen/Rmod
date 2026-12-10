//! Port of src/Options.lua.
//!
//! `MasterTbl` is the Lua `masterTbl()`/`optionTbl()` table of src/utils.lua.
//! It holds the lmod options (src/Options.lua), the spider command options
//! (src/spider.in.lua) and the runtime spider stacks (src/Spider.lua).

use crate::lval::{LTbl, LVal};
use std::cell::RefCell;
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
}

/// `masterTbl()` / `optionTbl()` of src/utils.lua.
pub fn master_tbl() -> Rc<RefCell<MasterTbl>> {
    MASTER_TBL.with(|t| t.clone())
}

impl MasterTbl {
    /// Lua view of `masterTbl()` for site Lua (Lua dest names as keys).
    pub fn to_ltbl(&self) -> LTbl {
        todo!("Options.lua:masterTbl (to Lua)")
    }

    /// Copy one Optiks result value into the field named by its Lua `dest`.
    pub fn set(&mut self, _dest: &str, _v: &LVal) {
        todo!("Options.lua:singleton (copy optTbl)")
    }
}

/// `Options:singleton(progName, usage, description)`: parse the command
/// line (and LMOD_OPTIONS) into `master_tbl()` and apply side effects.
pub fn singleton(_prog_name: &str, _usage: &str, _description: &str, _args: &[String]) {
    todo!("Options.lua:singleton")
}
