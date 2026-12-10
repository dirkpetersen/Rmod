//! Port of settarg/STT.lua.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// _SettargTable_: settarg state kept in the environment.
#[derive(Clone, Debug, Default)]
pub struct STT {
    /// "unknown", "empty" or a scenario name.
    pub build_scenario_state: String,
    pub targ_a: Vec<String>,
    /// extraT: set of TARG_EXTRA words.
    pub extra_t: BTreeMap<String, bool>,
    pub version: i64,
}

impl STT {
    /// STT:stt(): singleton, loaded from getSTT() on first use.
    pub fn stt() -> Rc<RefCell<STT>> {
        todo!("STT.lua:stt")
    }
    /// STT:get_targA()
    pub fn get_targ_a(&self) -> &[String] {
        &self.targ_a
    }
    /// STT:add2ExtraT()
    pub fn add2_extra_t(&mut self, key: &str) {
        self.extra_t.insert(key.to_string(), true);
    }
    /// STT:getBuildScenario(): None for unset or "empty".
    pub fn get_build_scenario(&self) -> Option<String> {
        todo!("STT.lua:getBuildScenario")
    }
    /// STT:getBuildScenarioState()
    pub fn get_build_scenario_state(&self) -> &str {
        &self.build_scenario_state
    }
    /// STT:setBuildScenarioState()
    pub fn set_build_scenario_state(&mut self, scenario: &str) {
        self.build_scenario_state = scenario.to_string();
    }
    /// STT:getEXTRA(): sorted extra words joined by "_".
    pub fn get_extra(&self) -> String {
        todo!("STT.lua:getEXTRA")
    }
    /// STT:removeFromExtra()
    pub fn remove_from_extra(&mut self, _rem_a: &[String]) {
        todo!("STT.lua:removeFromExtra")
    }
    /// STT:purgeExtraT()
    pub fn purge_extra_t(&mut self) {
        self.extra_t.clear();
    }
    /// STT:registerVars(tbl): targA = keys with a value.
    pub fn register_vars(&mut self, _tbl: &BTreeMap<String, Option<String>>) {
        todo!("STT.lua:registerVars")
    }
    /// STT:clearEnv(t, keepT): mark old TARG_* not in keepT as unset (None).
    pub fn clear_env(&self, _t: &mut BTreeMap<String, Option<crate::settarg::targ_value::TargValue>>, _keep_t: &BTreeMap<String, i64>) {
        todo!("STT.lua:clearEnv")
    }
    /// STT:serializeTbl(state): compact (pretty=false) or indented.
    pub fn serialize_tbl(&self, _pretty: bool) -> String {
        todo!("STT.lua:serializeTbl")
    }
}
