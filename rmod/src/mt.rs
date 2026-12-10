//! Port of src/MT.lua.
//!
//! The module table. It is serialized into the `_ModuleTable_` env vars
//! with serializeTbl; field names below map 1:1 to the serialized keys
//! (Lua keys that start with `__` are not serialized: they are the
//! non-`pub` style "private" fields here and are skipped by `to_ltbl`).

use crate::lval::LTbl;
use crate::mname::{EntryT, MName};
use crate::mrc::{ForbiddenT, ModuleKindT};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// One `mT[sn]` entry.
#[derive(Debug, Clone, Default)]
pub struct MtEntry {
    pub full_name: String,                    // fullName
    pub fn_: String,                          // fn
    pub user_name: String,                    // userName
    pub stack_depth: i64,                     // stackDepth
    pub orig_user_name: Option<String>,       // origUserName
    pub module_kind_t: Option<ModuleKindT>,   // moduleKindT
    pub forbidden_t: Option<ForbiddenT>,      // forbiddenT
    pub ref_count: Option<i64>,               // ref_count
    pub depends_on_any_a: Option<Vec<String>>, // depends_on_anyA
    pub status: String,                       // "active" | "inactive" | "pending"
    pub load_order: i64,                      // loadOrder
    /// propT[name][value] = 1 (shape is checked by ReadLmodRC:validPropValue).
    pub prop_t: LTbl,
    pub wv: Option<String>,                   // wV (false -> None)
    pub hash: Option<String>,
    pub action_a: Option<Vec<String>>,        // actionA
    pub mcmd_t_64: Option<BTreeMap<String, Vec<String>>>, // mcmdT_64
    pub mname_a: Option<Vec<EntryT>>,         // mnameA (inherit stack)
    /// depT = { depA = {...}, doaA = {{...}} }, entries {sn, version = get_version_description()}.
    pub dep_t: Option<LTbl>,
    /// __depends_on_any_ckA (not serialized).
    pub depends_on_any_ck_a: Option<Vec<String>>,
}

/// One element of `MT:list("userName"|"fullName"|"fullName_Meta", ...)`.
#[derive(Debug, Clone, Default)]
pub struct ListEntry {
    pub sn: String,
    pub full_name: String,
    pub user_name: String,
    pub name: String,
    pub fn_: String,
    pub load_order: i64,
    pub stack_depth: i64,
    pub ref_count: Option<i64>,
    pub depends_on_any_a: Option<Vec<String>>,
    pub display_name: String,
    pub orig_user_name: Option<String>,
    pub module_kind_t: Option<ModuleKindT>,
    pub forbidden_t: Option<ForbiddenT>,
}

/// Result of `MT:list(kind, status)`: plain names for "short"/"sn"/"both",
/// objects for "userName"/"fullName"/"fullName_Meta".
#[derive(Debug, Clone)]
pub enum ListResult {
    Names(Vec<String>),
    Entries(Vec<ListEntry>),
}

/// `__stickyA` entry (MT:addStickyA).
#[derive(Debug, Clone, Default)]
pub struct StickyEntry {
    pub sn: String,
    pub fn_: String,
    pub version: Option<String>,
    pub user_name: String,
}

/// Argument of MT:getMTfromFile (tt).
#[derive(Debug, Clone, Default)]
pub struct MtFromFileArgs {
    pub fn_: String,
    pub msg: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct MT {
    pub c_rebuild_time: Option<f64>,      // c_rebuildTime
    pub c_short_time: Option<f64>,        // c_shortTime
    pub m_t: BTreeMap<String, MtEntry>,   // mT
    pub mt_version: i64,                  // MTversion
    pub family: BTreeMap<String, String>,
    pub mpath_a: Vec<String>,             // mpathA
    /// depthT: paired2pathT(LMOD_MAXDEPTH), mpath -> maxdepth.
    pub depth_t: BTreeMap<String, i64>,
    pub system_base_mpath: Option<String>, // systemBaseMPATH
    pub mpath_ref_count_t: Option<LTbl>,   // mpathRefCountT
    conflict_t: BTreeMap<String, Vec<MName>>, // __conflictT (serialized as conflictT via MName:print())
    sticky_a: Vec<StickyEntry>,               // __stickyA
    load_t: BTreeMap<String, String>,         // __loadT
    change_mpath: bool,                       // __changeMPATH
}

impl MT {
    /// MT:name()
    pub fn name() -> &'static str {
        "_ModuleTable_"
    }
    /// l_new(self, s, restoreFn): parse a serialized MT (or None: fresh from env).
    pub fn new(_s: Option<&str>, _restore_fn: Option<&str>) -> MT {
        todo!("MT.lua:l_new")
    }
    /// MT:singleton(t); `testing` clears it first. The live MT is the one in
    /// the bottom frame; FrameStk::singleton() owns that copy.
    pub fn singleton(_testing: bool) -> Rc<RefCell<MT>> {
        todo!("MT.lua:singleton")
    }
    /// MT:__clearMT(t)
    pub fn clear_mt(_testing: bool) {
        todo!("MT.lua:__clearMT")
    }
    /// MT:__convertMT(v2)
    pub fn convert_mt(&mut self, _v2: &LTbl) {
        todo!("MT.lua:__convertMT")
    }
    /// Table form for serializeTbl (only non-`__` keys).
    pub fn to_ltbl(&self) -> LTbl {
        todo!("MT.lua:serializeTbl (table form)")
    }
    /// Build from the `_ModuleTable_` table (v3 or v2 via convert_mt).
    pub fn from_ltbl(_t: &LTbl) -> MT {
        todo!("MT.lua:l_new (table form)")
    }
    /// MT:add(mname, status, loadOrder)
    pub fn add(&mut self, _mname: &mut MName, _status: &str, _load_order: Option<i64>) {
        todo!("MT.lua:add")
    }
    /// MT:reportContents(t): (module names, "module use" paths).
    pub fn report_contents(&self, _fn: Option<&str>) -> (Vec<String>, Vec<String>) {
        todo!("MT.lua:reportContents")
    }
    /// MT:changeMPATH()
    pub fn change_mpath(&self) -> bool {
        self.change_mpath
    }
    /// MT:set_MPATH_change_flag()
    pub fn set_mpath_change_flag(&mut self) {
        self.change_mpath = true
    }
    /// MT:reset_MPATH_change_flag()
    pub fn reset_mpath_change_flag(&mut self) {
        self.change_mpath = false
    }
    /// MT:add_actionA(sn, action, value)
    pub fn add_action_a(&mut self, _sn: &str, _action: &str, _value: &str) {
        todo!("MT.lua:add_actionA")
    }
    /// MT:get_actionA(sn)
    pub fn get_action_a(&self, _sn: &str) -> Vec<String> {
        todo!("MT.lua:get_actionA")
    }
    /// MT:add_sh2mf_cmds(sn, script, mcmdA)
    pub fn add_sh2mf_cmds(&mut self, _sn: &str, _script: &str, _mcmd_a: &[String]) {
        todo!("MT.lua:add_sh2mf_cmds")
    }
    /// MT:get_sh2mf_cmds(sn, script)
    pub fn get_sh2mf_cmds(&self, _sn: &str, _script: &str) -> Option<Vec<String>> {
        todo!("MT.lua:get_sh2mf_cmds")
    }
    /// MT:setStatus(sn, status)
    pub fn set_status(&mut self, _sn: &str, _status: &str) {
        todo!("MT.lua:setStatus")
    }
    /// MT:status(sn)
    pub fn status(&self, _sn: &str) -> Option<String> {
        todo!("MT.lua:status")
    }
    /// MT:exists(sn, fullName)
    pub fn exists(&self, _sn: &str, _full_name: Option<&str>) -> bool {
        todo!("MT.lua:exists")
    }
    /// MT:moduleKindT(sn)
    pub fn module_kind_t(&self, _sn: &str) -> Option<ModuleKindT> {
        todo!("MT.lua:moduleKindT")
    }
    /// MT:setRebuildTime(long, short)
    pub fn set_rebuild_time(&mut self, long: Option<f64>, short: Option<f64>) {
        self.c_rebuild_time = long;
        self.c_short_time = short;
    }
    /// MT:serializeTbl(state); `pretty` = state == "pretty".
    pub fn serialize_tbl(&self, _pretty: bool) -> String {
        todo!("MT.lua:serializeTbl")
    }
    /// MT:encodeMT(): env var name -> value (build_MT_envT).
    pub fn encode_mt(&self) -> BTreeMap<String, String> {
        todo!("MT.lua:encodeMT")
    }
    /// MT:remove(sn)
    pub fn remove(&mut self, sn: &str) {
        self.m_t.remove(sn);
    }
    /// MT:list(kind, status)
    pub fn list(&self, _kind: &str, _status: &str) -> ListResult {
        todo!("MT.lua:list")
    }
    /// MT:empty()
    pub fn empty(&self) -> bool {
        self.m_t.is_empty()
    }
    /// MT:add_property(sn, name, value)
    pub fn add_property(&mut self, _sn: &str, _name: &str, _value: &str) {
        todo!("MT.lua:add_property")
    }
    /// MT:remove_property(sn, name, value)
    pub fn remove_property(&mut self, _sn: &str, _name: &str, _value: &str) {
        todo!("MT.lua:remove_property")
    }
    /// MT:list_w_property(idx, sn, style, legendT): row cells for ColumnTable.
    pub fn list_w_property(&self, _idx: usize, _sn: &str, _style: &str, _legend_t: &mut LTbl) -> Vec<String> {
        todo!("MT.lua:list_w_property")
    }
    /// MT:haveProperty(sn, propName, propValue)
    pub fn have_property(&self, _sn: &str, _prop_name: &str, _prop_value: &str) -> bool {
        todo!("MT.lua:haveProperty")
    }
    /// MT:have(sn, status)
    pub fn have(&self, _sn: &str, _status: &str) -> bool {
        todo!("MT.lua:have")
    }
    /// MT:find_possible_sn(userName): (matched, sn).
    pub fn find_possible_sn(&self, _user_name: &str) -> (bool, String) {
        todo!("MT.lua:find_possible_sn")
    }
    /// MT:lookup_w_userName(userName): sn or None.
    pub fn lookup_w_user_name(&self, _user_name: &str) -> Option<String> {
        todo!("MT.lua:lookup_w_userName")
    }
    /// MT:userName(sn)
    pub fn user_name(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.user_name.clone())
    }
    /// MT:fullName(sn)
    pub fn full_name(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.full_name.clone())
    }
    /// MT:wV(sn)
    pub fn wv(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).and_then(|e| e.wv.clone())
    }
    /// MT:fn(sn)
    pub fn fn_(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).map(|e| e.fn_.clone())
    }
    /// MT:version(sn)
    pub fn version(&self, _sn: &str) -> Option<String> {
        todo!("MT.lua:version")
    }
    /// MT:stackDepth(sn)
    pub fn stack_depth(&self, sn: &str) -> Option<i64> {
        self.m_t.get(sn).map(|e| e.stack_depth)
    }
    /// MT:safely_incr_ref_count(mname)
    pub fn safely_incr_ref_count(&mut self, _mname: &mut MName) {
        todo!("MT.lua:safely_incr_ref_count")
    }
    /// MT:decr_ref_count(sn)
    pub fn decr_ref_count(&mut self, _sn: &str) -> Option<i64> {
        todo!("MT.lua:decr_ref_count")
    }
    /// MT:get_ref_count(sn)
    pub fn get_ref_count(&self, sn: &str) -> Option<i64> {
        self.m_t.get(sn).and_then(|e| e.ref_count)
    }
    /// MT:get_depends_on_anyA(sn)
    pub fn get_depends_on_any_a(&self, _sn: &str) -> Option<Vec<String>> {
        todo!("MT.lua:get_depends_on_anyA")
    }
    /// MT:save_depends_on_any(sn, child_sn)
    pub fn save_depends_on_any(&mut self, _sn: &str, _child_sn: &str) {
        todo!("MT.lua:save_depends_on_any")
    }
    /// MT:pop_depends_on_any(sn)
    pub fn pop_depends_on_any(&mut self, _sn: &str) -> Option<String> {
        todo!("MT.lua:pop_depends_on_any")
    }
    /// MT:pop_depends_on_any_ck(sn)
    pub fn pop_depends_on_any_ck(&mut self, _sn: &str) -> Option<String> {
        todo!("MT.lua:pop_depends_on_any_ck")
    }
    /// MT:updateMPathA(value): string is split on ':', None clears.
    pub fn update_mpath_a_str(&mut self, _value: Option<&str>) {
        todo!("MT.lua:updateMPathA")
    }
    /// MT:updateMPathA(value) with a table value.
    pub fn update_mpath_a(&mut self, value: Vec<String>) {
        self.mpath_a = value;
    }
    /// MT:modulePathA()
    pub fn module_path_a(&self) -> &[String] {
        &self.mpath_a
    }
    /// MT:maxDepthT()
    pub fn max_depth_t(&self) -> &BTreeMap<String, i64> {
        &self.depth_t
    }
    /// MT:getShortTime()
    pub fn get_short_time(&self) -> Option<f64> {
        self.c_short_time
    }
    /// MT:getRebuildTime()
    pub fn get_rebuild_time(&self) -> Option<f64> {
        self.c_rebuild_time
    }
    /// MT:addStickyA(sn)
    pub fn add_sticky_a(&mut self, _sn: &str) {
        todo!("MT.lua:addStickyA")
    }
    /// MT:getStickyA()
    pub fn get_sticky_a(&self) -> &[StickyEntry] {
        &self.sticky_a
    }
    /// MT:userLoad(sn, userName)
    pub fn user_load(&mut self, sn: &str, user_name: &str) {
        self.load_t.insert(sn.to_string(), user_name.to_string());
    }
    /// MT:reportChanges()
    pub fn report_changes(&self) {
        todo!("MT.lua:reportChanges")
    }
    /// MT:setfamily(familyNm, mName): previous holder of the family.
    pub fn setfamily(&mut self, _family_nm: &str, _m_name: &str) -> Option<String> {
        todo!("MT.lua:setfamily")
    }
    /// MT:unsetfamily(familyNm)
    pub fn unsetfamily(&mut self, _family_nm: &str) {
        todo!("MT.lua:unsetfamily")
    }
    /// MT:getfamily(familyNm) (the nil-arg form is `self.family`).
    pub fn getfamily(&self, family_nm: &str) -> Option<String> {
        self.family.get(family_nm).cloned()
    }
    /// MT:pushInheritFn(sn, mname)
    pub fn push_inherit_fn(&mut self, _sn: &str, _mname: &mut MName) {
        todo!("MT.lua:pushInheritFn")
    }
    /// MT:popInheritFn(sn)
    pub fn pop_inherit_fn(&mut self, _sn: &str) -> Option<MName> {
        todo!("MT.lua:popInheritFn")
    }
    /// MT:hideHash()
    pub fn hide_hash(&mut self) {
        todo!("MT.lua:hideHash")
    }
    /// MT:getHash(sn)
    pub fn get_hash(&self, sn: &str) -> Option<String> {
        self.m_t.get(sn).and_then(|e| e.hash.clone())
    }
    /// MT:setHashSum()
    pub fn set_hash_sum(&mut self) {
        todo!("MT.lua:setHashSum")
    }
    /// MT:getMTfromFile(tt). Not `&mut self`: it rebuilds the FrameStk and MT.
    pub fn get_mt_from_file(_this: &Rc<RefCell<MT>>, _tt: &MtFromFileArgs) -> bool {
        todo!("MT.lua:getMTfromFile")
    }
    /// MT:extractModulesFiles(): (changed, LOADEDMODULES, _LMFILES_).
    pub fn extract_modules_files(&self) -> (bool, Option<String>, Option<String>) {
        todo!("MT.lua:extractModulesFiles")
    }
    /// MT:setMpathRefCountT(refCountT)
    pub fn set_mpath_ref_count_t(&mut self, ref_count_t: LTbl) {
        self.mpath_ref_count_t = Some(ref_count_t);
    }
    /// MT:hideMpathRefCountT()
    pub fn hide_mpath_ref_count_t(&mut self) {
        self.mpath_ref_count_t = None;
    }
    /// MT:resetMPATH2system(): returns systemBaseMPATH.
    pub fn reset_mpath2system(&mut self) -> Option<String> {
        todo!("MT.lua:resetMPATH2system")
    }
    /// MT:name_w_possible_alias(entry, kind)
    pub fn name_w_possible_alias(&self, _entry: &ListEntry, _kind: &str) -> String {
        todo!("MT.lua:name_w_possible_alias")
    }
    /// MT:registerConflicts(mname, mA)
    pub fn register_conflicts(&mut self, _mname: &mut MName, _m_a: &[MName]) {
        todo!("MT.lua:registerConflicts")
    }
    /// MT:removeConflicts(mname)
    pub fn remove_conflicts(&mut self, _mname: &mut MName) {
        todo!("MT.lua:removeConflicts")
    }
    /// MT:haveDSConflict(mnameIn): sn of the module that conflicts.
    pub fn have_ds_conflict(&mut self, _mname_in: &mut MName) -> Option<String> {
        todo!("MT.lua:haveDSConflict")
    }
    /// MT:record_depends_on(sn, mA)
    pub fn record_depends_on(&mut self, _sn: &str, _m_a: &mut [MName]) {
        todo!("MT.lua:record_depends_on")
    }
    /// MT:record_depends_on_any(sn, mA)
    pub fn record_depends_on_any(&mut self, _sn: &str, _m_a: &mut [MName]) {
        todo!("MT.lua:record_depends_on_any")
    }
    /// MT:check_deps(sn): reports via MCP:addMissingDepModule.
    pub fn check_deps(&self, _sn: &str) {
        todo!("MT.lua:check_deps")
    }
}

/// __removeEnvMT(): unset `_ModuleTable_Sz_` and `_ModuleTableNNN_`.
pub fn remove_env_mt() {
    todo!("MT.lua:__removeEnvMT")
}
