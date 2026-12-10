//! Port of src/Configuration.lua.

use crate::tools::cosmic::Cosmic;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// One row of the config table: `{k = description, v = value, n = env var}`.
#[derive(Debug, Clone)]
pub struct ConfigEntry {
    pub k: String,
    pub v: String,
    pub n: Option<String>,
}

/// Configuration singleton: `tbl` keyed by the Lua short key (pairsByKeys order).
#[derive(Debug, Clone)]
pub struct Configuration {
    pub tbl: BTreeMap<String, ConfigEntry>,
}

impl Configuration {
    /// Configuration:singleton() (l_new builds tbl, assigns LMOD_SITEPACKAGE_LOCATION).
    pub fn singleton() -> Rc<RefCell<Configuration>> {
        todo!("Configuration.lua:singleton")
    }

    /// Configuration:report{mini=...}
    pub fn report(&self, mini: bool) -> String {
        todo!("Configuration.lua:report {mini}")
    }

    /// Configuration:report_json()
    pub fn report_json(&self) -> String {
        todo!("Configuration.lua:report_json")
    }
}

/// Text report builder used by `Configuration::report` (ported from staging).
pub fn build_report(_tbl: &BTreeMap<String, ConfigEntry>, _cosmic: &Cosmic, _mini: bool) -> String {
    todo!("Configuration.lua:report")
}

/// JSON report builder used by `Configuration::report_json` (ported from staging).
pub fn build_report_json(_tbl: &BTreeMap<String, ConfigEntry>) -> String {
    todo!("Configuration.lua:report_json")
}
