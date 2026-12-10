//! Port of settarg/ProcessModuleTable.lua.

use std::collections::BTreeMap;

use crate::settarg::build_target::TargTbl;

/// extractVersion(fullName, sn): None if no version part.
pub fn extract_version(_full_name: &str, _sn: &str) -> Option<String> {
    todo!("ProcessModuleTable.lua:extractVersion")
}

/// processModuleTable(mt_string, targetTbl, tbl): set TARG_* from loaded modules.
pub fn process_module_table(_mt_string: Option<&str>, _target_tbl: &mut BTreeMap<String, i64>, _tbl: &mut TargTbl) {
    todo!("ProcessModuleTable.lua:processModuleTable")
}
