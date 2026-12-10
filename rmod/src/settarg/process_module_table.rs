//! Port of settarg/ProcessModuleTable.lua.

use std::collections::BTreeMap;

use crate::lval::{LKey, LVal};
use crate::settarg::build_target::TargTbl;
use crate::settarg::cmd_line_options::option_tbl;
use crate::settarg::targ_value::TargValue;
use crate::settarg::utils::{load_global, lstr};

/// extractVersion(fullName, sn): None if no version part.
pub fn extract_version(full_name: &str, sn: &str) -> Option<String> {
    let rest = full_name.strip_prefix(sn).map(|r| r.strip_prefix('/').unwrap_or(r)).unwrap_or(full_name);
    (!rest.is_empty()).then(|| rest.to_string())
}

/// processModuleTable(mt_string, targetTbl, tbl): set TARG_* from loaded modules.
pub fn process_module_table(mt_string: Option<&str>, target_tbl: &mut BTreeMap<String, i64>, tbl: &mut TargTbl) {
    let Some(mt_string) = mt_string else { return };
    let mt = load_global(mt_string, "_ModuleTable_").unwrap_or_else(|e| {
        eprintln!("settarg: unable to load _ModuleTable_: {e}");
        LVal::Tbl(Default::default())
    });
    let mt_t = mt.as_tbl().and_then(|t| t.get(&LKey::from("mT"))).and_then(LVal::as_tbl).cloned().unwrap_or_default();
    let o = option_tbl();
    let o = o.borrow();
    // shortcut: sorted order instead of Lua pairs() hash order; only matters when two loaded modules share a kind.
    for (sn, v) in &mt_t {
        let LKey::Str(sn) = sn else { continue };
        let field = |f: &str| v.as_tbl().and_then(|t| t.get(&LKey::from(f))).and_then(lstr);
        for key in o.string_kind_tbl.get(sn).into_iter().flatten() {
            if field("status").as_deref() == Some("active") && target_tbl.contains_key(key) {
                target_tbl.insert(key.clone(), -1);
                let version = extract_version(&field("fullName").unwrap_or_default(), sn);
                tbl.insert(format!("TARG_{}", key.to_uppercase()), Some(TargValue::Module { sn: sn.clone(), version }));
            }
        }
    }
    for (k, v) in target_tbl.iter() {
        if *v != -1 {
            tbl.remove(&format!("TARG_{}", k.to_uppercase()));
        }
    }
}
