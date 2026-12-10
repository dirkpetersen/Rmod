//! Port of tools/Optiks.lua, tools/Optiks_Option.lua.

use crate::lval::{LTbl, LVal};

/// Optiks_Option `action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Store,
    StoreTrue,
    StoreFalse,
    Append,
    Count,
}

/// Optiks_Option `type` (default "string").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptType {
    #[default]
    String,
    Number,
}

/// Optiks_Option: the table given to `add_option{...}`.
#[derive(Debug, Clone)]
pub struct OptiksOption {
    pub name: Vec<String>,
    pub dest: String,
    pub action: Action,
    pub default: Option<LVal>,
    pub help: Option<String>,
    pub type_: OptType,
    /// `system = true`: Optiks' own -h/--version, silently skipped on duplicates.
    pub system: bool,
}

impl OptiksOption {
    /// Optiks_Option:optionNames(): names plus `_` -> `-` variants.
    pub fn option_names(&self) -> Vec<String> {
        todo!("Optiks_Option.lua:optionNames")
    }
}

/// Ctor table of `Optiks:new{...}`.
#[derive(Default)]
pub struct OptiksArgs {
    pub usage: Option<String>,
    pub prog_name: Option<String>,
    pub version: Option<String>,
    pub env_arg: Option<String>,
    pub descript: String,
    /// `error`: default writes to stderr and exits.
    pub error: Option<fn(&str)>,
    /// `exit`: default `os.exit`.
    pub exit: Option<fn(i32)>,
    /// `prt`: default writes to stdout.
    pub prt: Option<fn(&str)>,
}

/// Optiks: command line parser.
pub struct Optiks {
    pub prog_name: String,
    pub usage: String,
    pub version: Option<String>,
    pub env_arg: Option<String>,
    pub descript: String,
    pub error: fn(&str),
    pub exit: fn(i32),
    pub prt: fn(&str),
    pub opt_a: Vec<OptiksOption>,
}

impl Optiks {
    /// Optiks:new(t)
    pub fn new(_t: OptiksArgs) -> Optiks {
        todo!("Optiks.lua:new")
    }
    /// Optiks:add_option(myTable)
    pub fn add_option(&mut self, _opt: OptiksOption) {
        todo!("Optiks.lua:add_option")
    }
    /// Optiks:parse(arg) -> (argTbl keyed by dest, positional args).
    pub fn parse(&mut self, _arg_in: &[String]) -> (LTbl, Vec<String>) {
        todo!("Optiks.lua:parse")
    }
    /// Optiks:buildHelpMsg()
    pub fn build_help_msg(&self) -> String {
        todo!("Optiks.lua:buildHelpMsg")
    }
    /// Optiks:printHelp()
    pub fn print_help(&self) {
        todo!("Optiks.lua:printHelp")
    }
    /// Optiks:buildManPod()
    pub fn build_man_pod(&self) -> String {
        todo!("Optiks.lua:buildManPod")
    }
}
