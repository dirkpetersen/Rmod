//! Port of src/MName.lua.
//!
//! User-facing module name, resolved lazily (l_lazyEval) on the first call
//! of sn()/fn()/version()/... That is why those getters take `&mut self`.
//!
//! The Lua subclasses MN_Exact/MN_Match/MN_Latest/MN_Between only change
//! `steps()`, `show()` and `prereq()`. Rust keeps one struct with an
//! `MnKind` tag; the methods dispatch to the mn_* modules with a `match`.
//! (A trait would need `Box<dyn>` in MT/FrameStk and buys nothing here.)

use crate::module_a::FileA;
use crate::mrc::{ForbiddenT, ModuleKindT};
use crate::mt::MT;
use crate::lval::LTbl;

/// Which MN_* "class" this MName is (s_findT[action]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MnKind {
    Exact,
    Match,
    Latest,
    /// between, atleast, atmost
    Between,
}

/// One of `s_rangeFuncT`: `<=` or `<`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeOp {
    Le,
    Lt,
}

/// Table argument of MName:new("entryT"|"inherit", t) and MT mnameA entries.
#[derive(Debug, Clone, Default)]
pub struct EntryT {
    pub sn: String,
    pub fn_: String,
    pub version: Option<String>,
    pub user_name: String,
    pub wv: Option<String>,
}

/// A successful step result (`found == true` return values of find_*).
#[derive(Debug, Clone, Default)]
pub struct StepHit {
    pub fn_: String,
    pub version: Option<String>,
    pub wv: Option<String>,
    pub module_kind_t: ModuleKindT,
    pub mpath: Option<String>,
}

/// A search step (MName.find_exact_match, find_latest, ...).
pub type Step = fn(&mut MName, &mut FileA) -> Option<StepHit>;

/// MName:get_version_description(): {kind = "between"|"fixed"|"bool", value}.
#[derive(Debug, Clone, PartialEq)]
pub enum VersionDescription {
    Between(Option<String>, Option<String>),
    Fixed(String),
    Bool,
}

/// An element of the argT that MName:buildA takes: a name or an MName
/// built by between()/latest()/atleast()/atmost().
#[derive(Debug, Clone)]
pub enum MNameArg {
    Name(String),
    MName(MName),
}

#[derive(Debug, Clone)]
pub struct MName {
    pub(crate) kind: MnKind,
    pub(crate) action: String,          // __action
    pub(crate) s_type: String,          // __sType: "load"|"mt"|"entryT"|"inherit"
    pub(crate) evaluated: bool,         // __evaluated
    pub(crate) is_orig: Option<String>, // __isOrig
    pub(crate) ie_orig: Option<String>, // __ieOrig
    pub(crate) is: Option<String>,      // __is
    pub(crate) ie: Option<String>,      // __ie
    pub(crate) have_range: bool,        // __have_range
    pub(crate) range: [String; 2],      // __range (parsed versions)
    pub(crate) range_fn_a: [RangeOp; 2], // __range_fnA
    pub(crate) show_range: [Option<String>; 2], // __show_range
    pub(crate) user_name: String,       // __userName
    pub(crate) orig_user_name: Option<String>, // __origUserName
    pub(crate) sn: Option<String>,      // __sn
    pub(crate) version: Option<String>, // __version
    pub(crate) fn_: Option<String>,     // __fn
    pub(crate) version_str: Option<String>, // __versionStr
    pub(crate) logical_version_for_user_name: Option<String>,
    pub(crate) dot_hidden_alias_load: bool,
    pub(crate) depends_on: bool,        // __dependsOn
    pub(crate) module_kind_t: Option<ModuleKindT>,
    pub(crate) forbidden_t: Option<ForbiddenT>,
    pub(crate) ref_count: Option<i64>,
    pub(crate) depends_on_any_a: Option<Vec<String>>,
    pub(crate) wv: Option<String>,      // __wV
    pub(crate) stack_depth: Option<i64>,
    pub(crate) mpath: Option<String>,
    pub(crate) full_name: Option<String>, // __fullName (inherit only)
    pub(crate) inherit_t: Option<EntryT>, // __t (inherit only)
}

impl MName {
    /// MName:new(sType, name, action, is, ie) for sType "load" or "mt".
    pub fn new(_s_type: &str, _name: &str, _action: Option<&str>, _is: Option<&str>, _ie: Option<&str>) -> MName {
        todo!("MName.lua:new")
    }
    /// MName:new("entryT"|"inherit", t)
    pub fn new_from_entry(_s_type: &str, _t: EntryT) -> MName {
        todo!("MName.lua:new(entryT/inherit)")
    }
    /// MName:buildA(sType, argT)
    pub fn build_a(_s_type: &str, _arg_a: Vec<MNameArg>) -> Vec<MName> {
        todo!("MName.lua:buildA")
    }
    /// MName:className() (my_name of the MN_* class).
    pub fn class_name(&self) -> &'static str {
        match self.kind {
            MnKind::Exact => crate::mn_exact::MY_NAME,
            MnKind::Match => crate::mn_match::MY_NAME,
            MnKind::Latest => crate::mn_latest::MY_NAME,
            MnKind::Between => crate::mn_between::MY_NAME,
        }
    }
    /// self:steps() of the MN_* class.
    pub fn steps(&self) -> &'static [Step] {
        match self.kind {
            MnKind::Exact => crate::mn_exact::steps(),
            MnKind::Match => crate::mn_match::steps(),
            MnKind::Latest => crate::mn_latest::steps(),
            MnKind::Between => crate::mn_between::steps(),
        }
    }
    /// l_lazyEval(self)
    fn lazy_eval(&mut self) {
        todo!("MName.lua:l_lazyEval")
    }
    /// MName:valid(): the fn if found.
    pub fn valid(&mut self) -> Option<String> {
        todo!("MName.lua:valid")
    }
    /// MName:moduleKindT(): None for normal modules.
    pub fn module_kind_t(&self) -> Option<ModuleKindT> {
        todo!("MName.lua:moduleKindT")
    }
    /// MName:isVisible()
    pub fn is_visible(&self) -> bool {
        self.module_kind_t.as_ref().map_or(true, |t| t.kind == "normal")
    }
    /// MName:userName()
    pub fn user_name(&self) -> String {
        self.user_name.clone()
    }
    /// MName:origUserName()
    pub fn orig_user_name(&self) -> Option<String> {
        self.orig_user_name.clone()
    }
    /// MName:sn()
    pub fn sn(&mut self) -> Option<String> {
        todo!("MName.lua:sn")
    }
    /// MName:fn()
    pub fn fn_(&mut self) -> Option<String> {
        todo!("MName.lua:fn")
    }
    /// MName:version()
    pub fn version(&mut self) -> Option<String> {
        todo!("MName.lua:version")
    }
    /// MName:wV()
    pub fn wv(&mut self) -> Option<String> {
        todo!("MName.lua:wV")
    }
    /// MName:stackDepth()
    pub fn stack_depth(&mut self) -> i64 {
        todo!("MName.lua:stackDepth")
    }
    /// MName:setStackDepth(depth)
    pub fn set_stack_depth(&mut self, depth: i64) {
        self.stack_depth = Some(depth);
    }
    /// MName:set_ref_count(count)
    pub fn set_ref_count(&mut self, count: Option<i64>) {
        self.ref_count = count;
    }
    /// MName:set_depends_on_anyA(depends_on_anyA)
    pub fn set_depends_on_any_a(&mut self, a: Option<Vec<String>>) {
        self.depends_on_any_a = a;
    }
    /// MName:get_depends_on_anyA()
    pub fn get_depends_on_any_a(&mut self) -> Option<Vec<String>> {
        todo!("MName.lua:get_depends_on_anyA")
    }
    /// MName:ref_count()
    pub fn ref_count(&mut self) -> Option<i64> {
        todo!("MName.lua:ref_count")
    }
    /// MName:fullName()
    pub fn full_name(&mut self) -> Option<String> {
        todo!("MName.lua:fullName")
    }
    /// MName:dotHiddenAliasLoad()
    pub fn dot_hidden_alias_load(&mut self) -> bool {
        todo!("MName.lua:dotHiddenAliasLoad")
    }
    /// MName.find_exact_match (step)
    pub fn find_exact_match(&mut self, _file_a: &mut FileA) -> Option<StepHit> {
        todo!("MName.lua:find_exact_match")
    }
    /// MName.find_exact_match_meta_module (step)
    pub fn find_exact_match_meta_module(&mut self, _file_a: &mut FileA) -> Option<StepHit> {
        todo!("MName.lua:find_exact_match_meta_module")
    }
    /// MName.find_highest (step)
    pub fn find_highest(&mut self, _file_a: &mut FileA) -> Option<StepHit> {
        todo!("MName.lua:find_highest")
    }
    /// MName.find_latest (step)
    pub fn find_latest(&mut self, _file_a: &mut FileA) -> Option<StepHit> {
        todo!("MName.lua:find_latest")
    }
    /// MName.find_between (step)
    pub fn find_between(&mut self, _file_a: &mut FileA) -> Option<StepHit> {
        todo!("MName.lua:find_between")
    }
    /// MName:isloaded()
    pub fn isloaded(&mut self) -> bool {
        todo!("MName.lua:isloaded")
    }
    /// MName:isPending()
    pub fn is_pending(&mut self) -> bool {
        todo!("MName.lua:isPending")
    }
    /// MName:defaultKind(): "marked"|"system"|"user"|"none".
    pub fn default_kind(&mut self) -> String {
        todo!("MName.lua:defaultKind")
    }
    /// self:prereq(): the missing name to report, or None if satisfied.
    pub fn prereq(&mut self) -> Option<String> {
        match self.kind {
            MnKind::Latest => crate::mn_latest::prereq(self),
            MnKind::Between => crate::mn_between::prereq(self),
            _ => self.prereq_base(),
        }
    }
    /// MName:prereq() (base class version)
    pub fn prereq_base(&mut self) -> Option<String> {
        todo!("MName.lua:prereq")
    }
    /// MName:conflictCk(mt): userName (or fullName) in conflict.
    pub fn conflict_ck(&mut self, _mt: &MT) -> Option<String> {
        todo!("MName.lua:conflictCk")
    }
    /// MName:downstreamConflictCk(mnameIn)
    pub fn downstream_conflict_ck(&mut self, _mname_in: &mut MName) -> Option<String> {
        todo!("MName.lua:downstreamConflictCk")
    }
    /// MName:forbiddenT()
    pub fn forbidden_t(&self) -> Option<ForbiddenT> {
        self.forbidden_t.clone()
    }
    /// MName:set_depends_on_flag(value): number > 0 or true.
    pub fn set_depends_on_flag(&mut self, value: bool) -> &mut Self {
        self.depends_on = value;
        self
    }
    /// MName:get_depends_on_flag()
    pub fn get_depends_on_flag(&self) -> bool {
        self.depends_on
    }
    /// MName:reset()
    pub fn reset(&mut self) {
        todo!("MName.lua:reset")
    }
    /// MName:actionName()
    pub fn action_name(&self) -> &str {
        &self.action
    }
    /// self:show()
    pub fn show(&mut self) -> String {
        match self.kind {
            MnKind::Latest => crate::mn_latest::show(self),
            MnKind::Between => crate::mn_between::show(self),
            _ => self.show_base(),
        }
    }
    /// MName:show() (base class version)
    pub fn show_base(&self) -> String {
        format!("\"{}\"", self.user_name)
    }
    /// MName:print(): {sType, userName, action, is, ie} for MT conflictT.
    pub fn print(&self) -> LTbl {
        todo!("MName.lua:print")
    }
    /// MName:get_version_description()
    pub fn get_version_description(&mut self) -> VersionDescription {
        todo!("MName.lua:get_version_description")
    }
}
