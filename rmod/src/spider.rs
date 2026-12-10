//! Port of src/Spider.lua.
//!
//! spiderT, dbT, mpathMapT, providedByT, brokenT, kywdT are `LTbl`: they are
//! written as Lua cache files (serializeTbl) and read back.

use crate::lval::LTbl;
use crate::modfuncs::ArgT;
use std::collections::{BTreeMap, BTreeSet};

/// Spider object: only state is the exact-match name (`__name`).
#[derive(Debug, Clone, Default)]
pub struct Spider {
    name: Option<String>,
}

impl Spider {
    /// Spider:new()
    pub fn new() -> Spider {
        Spider::default()
    }

    /// Spider:searchSpiderDB(strA, dbT, providedByT) -> (kywdT, kywdExtsT).
    pub fn search_spider_db(&self, _str_a: &[String], _db_t: &LTbl, _provided_by_t: &LTbl) -> (LTbl, LTbl) {
        todo!("Spider.lua:searchSpiderDB")
    }

    /// Spider:findAllModules(mpathA, spiderT, brokenT, mpathMapT).
    /// Cache.lua calls it under pcall: Err holds the error message.
    pub fn find_all_modules(
        &mut self,
        _mpath_a: &[String],
        _spider_t: &mut LTbl,
        _broken_t: &mut LTbl,
        _mpath_map_t: &mut LTbl,
    ) -> Result<(), String> {
        todo!("Spider.lua:findAllModules")
    }

    /// Spider:buildDbT(mpathMapT, spiderT, dbT): fills dbT.
    pub fn build_db_t(&self, _mpath_map_t: &LTbl, _spider_t: &LTbl, _db_t: &mut LTbl) {
        todo!("Spider.lua:buildDbT")
    }

    /// Spider:buildProvideByT(dbT, providedByT): fills providedByT.
    pub fn build_provide_by_t(&self, _db_t: &LTbl, _provided_by_t: &mut LTbl) {
        todo!("Spider.lua:buildProvideByT")
    }

    /// Spider:Level0_terse(dbT, providedByT)
    pub fn level0_terse(&self, _db_t: &LTbl, _provided_by_t: &LTbl) -> String {
        todo!("Spider.lua:Level0_terse")
    }

    /// Spider:Level0(dbT, providedByT)
    pub fn level0(&self, _db_t: &LTbl, _provided_by_t: &LTbl) -> String {
        todo!("Spider.lua:Level0")
    }

    /// Spider:Level0Helper(dbT, providedByT, a): appends output pieces to `a`.
    pub fn level0_helper(&self, _db_t: &LTbl, _provided_by_t: &LTbl, _a: &mut Vec<String>) {
        todo!("Spider.lua:Level0Helper")
    }

    /// Spider:setExactMatch(name)
    pub fn set_exact_match(&mut self, name: &str) {
        self.name = Some(name.to_string());
    }

    /// Spider:getExactMatch()
    pub fn get_exact_match(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Spider:spiderSearch(dbT, providedByT, userSearchPat, helpFlg)
    pub fn spider_search(&mut self, _db_t: &LTbl, _provided_by_t: &LTbl, _user_search_pat: &str, _help_flg: bool) -> String {
        todo!("Spider.lua:spiderSearch")
    }

    /// Spider:listModules(dbT): set of all module file names.
    pub fn list_modules(&self, _db_t: &LTbl) -> BTreeSet<String> {
        todo!("Spider.lua:listModules")
    }

    /// Spider:dictModules(T, tbl): name (without .lua) -> 0.
    pub fn dict_modules(&self, _t: &LTbl, _tbl: &mut BTreeMap<String, i64>) {
        todo!("Spider.lua:dictModules")
    }
}

/// Global `processLPATH(value)`: record lib dir in the current moduleT.
pub fn process_lpath(_value: &str) {
    todo!("Spider.lua:processLPATH")
}

/// Global `processPATH(value)`: record bin dir in the current moduleT.
pub fn process_path(_value: &str) {
    todo!("Spider.lua:processPATH")
}

/// Global `processDIR(value)`: record dir in the current moduleT.
pub fn process_dir(_value: &str) {
    todo!("Spider.lua:processDIR")
}

/// Global `Spider_dynamic_mpath()`: mark current moduleT as changeMPATH.
pub fn spider_dynamic_mpath() {
    todo!("Spider.lua:Spider_dynamic_mpath")
}

/// Global `Spider_append_path(kind, t)`: kind is "prepend" or "append".
pub fn spider_append_path(_kind: &str, _t: &ArgT) {
    todo!("Spider.lua:Spider_append_path")
}
