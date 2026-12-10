//! Port of settarg/STT.lua.

use crate::lval::{array, LKey, LTbl, LVal};
use crate::settarg::build_target::TargTbl;
use crate::settarg::utils::{get_stt, ipairs_str, load_global, st_error};
use crate::tools::serialize_tbl::{serialize_tbl, Opts};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// _SettargTable_: settarg state kept in the environment.
#[derive(Clone, Debug)]
pub struct STT {
    /// "unknown", "empty" or a scenario name (None: missing in the env table).
    pub build_scenario_state: Option<String>,
    pub targ_a: Vec<String>,
    /// extraT: set of TARG_EXTRA words.
    pub extra_t: BTreeSet<String>,
    pub version: f64,
}

thread_local! {
    static S_STT: RefCell<Option<Rc<RefCell<STT>>>> = const { RefCell::new(None) };
}

impl STT {
    /// STT:stt(): singleton, loaded from getSTT() on first use. Exits 1 if
    /// the env table does not load.
    pub fn stt() -> Rc<RefCell<STT>> {
        if let Some(s) = S_STT.with(|s| s.borrow().clone()) {
            return s;
        }
        let s = Rc::new(RefCell::new(STT::load().unwrap_or_else(|e| std::process::exit(e))));
        S_STT.with(|c| *c.borrow_mut() = Some(s.clone()));
        s
    }

    /// l_new: the table from the environment, or a fresh one.
    fn load() -> Result<STT, i32> {
        let Some(s) = get_stt() else {
            return Ok(STT { build_scenario_state: Some("unknown".into()), targ_a: vec![], extra_t: BTreeSet::new(), version: 1.0 });
        };
        let v = load_global(&s, "_SettargTable_").map_err(|e| {
            eprintln!("settarg: unable to load _SettargTable_: {e}");
            1
        })?;
        let t = v.as_tbl().cloned().unwrap_or_default();
        let get = |k: &str| t.get(&LKey::from(k));
        let version = get("version");
        let o = STT {
            build_scenario_state: get("buildScenarioState").and_then(LVal::as_str).map(str::to_string),
            targ_a: get("targA").and_then(LVal::as_tbl).map(ipairs_str).unwrap_or_default(),
            extra_t: get("extraT")
                .and_then(LVal::as_tbl)
                .map(|m| {
                    m.keys()
                        .filter_map(|k| match k {
                            LKey::Str(s) => Some(s.clone()),
                            LKey::Int(n) => Some(n.to_string()),
                            LKey::Bool(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            version: match version {
                Some(LVal::Int(n)) => *n as f64,
                Some(LVal::Num(n)) => *n,
                _ => f64::NAN,
            },
        };
        if o.version != 1.0 {
            let ev = version.and_then(crate::settarg::utils::lstr).unwrap_or_else(|| "nil".into());
            st_error(&["Settarg Table Versions do not match: \n  settarg table version: 1\n  environment version: ", &ev, "\n"]);
        }
        Ok(o)
    }

    /// STT:get_targA()
    pub fn get_targ_a(&self) -> &[String] {
        &self.targ_a
    }
    /// STT:add2ExtraT()
    pub fn add2_extra_t(&mut self, key: &str) {
        self.extra_t.insert(key.to_string());
    }
    /// STT:getBuildScenario(): None for unset or "empty".
    pub fn get_build_scenario(&self) -> Option<String> {
        self.build_scenario_state.clone().filter(|s| s != "empty")
    }
    /// STT:getBuildScenarioState()
    pub fn get_build_scenario_state(&self) -> Option<&str> {
        self.build_scenario_state.as_deref()
    }
    /// STT:setBuildScenarioState()
    pub fn set_build_scenario_state(&mut self, scenario: &str) {
        self.build_scenario_state = Some(scenario.to_string());
    }
    /// STT:getEXTRA(): sorted extra words joined by "_".
    pub fn get_extra(&self) -> String {
        self.extra_t.iter().cloned().collect::<Vec<_>>().join("_")
    }
    /// STT:removeFromExtra()
    pub fn remove_from_extra(&mut self, rem_a: &[String]) {
        for r in rem_a {
            self.extra_t.remove(r);
        }
    }
    /// STT:purgeExtraT()
    pub fn purge_extra_t(&mut self) {
        self.extra_t.clear();
    }
    /// STT:registerVars(tbl): targA = keys with a value.
    pub fn register_vars(&mut self, tbl: &BTreeMap<String, Option<String>>) {
        self.targ_a = tbl.iter().filter(|(_, v)| v.is_some()).map(|(k, _)| k.clone()).collect();
    }
    /// STT:clearEnv(t, keepT): drop old TARG_* not in keepT (a false entry
    /// acts like a missing one, so it is removed).
    pub fn clear_env(&self, t: &mut TargTbl, keep_t: &BTreeMap<String, i64>) {
        for key in &self.targ_a {
            let s = key.get(5..).unwrap_or("").to_lowercase().replace("_family", "");
            if !keep_t.contains_key(&s) {
                t.remove(key);
            }
        }
    }
    /// STT:serializeTbl(state): compact (pretty=false) or indented.
    pub fn serialize_tbl(&self, pretty: bool) -> String {
        let mut t = LTbl::new();
        if let Some(s) = &self.build_scenario_state {
            t.insert("buildScenarioState".into(), s.as_str().into());
        }
        t.insert("extraT".into(), LVal::Tbl(self.extra_t.iter().map(|k| (k.as_str().into(), LVal::Bool(true))).collect()));
        t.insert("targA".into(), LVal::Tbl(array(self.targ_a.iter().map(|s| s.as_str().into()))));
        t.insert("version".into(), LVal::Num(self.version));
        let o = Opts { name: Some("_SettargTable_".into()), indent: pretty.then(String::new), ..Default::default() };
        let s = serialize_tbl(&o, &LVal::Tbl(t));
        if pretty {
            s
        } else {
            s.chars().filter(|c| !crate::tools::column_table::is_space(*c)).collect()
        }
    }
}
