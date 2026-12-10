//! Port of src/LocationT.lua.
//!
//! locationT: sn -> {fileT, dirT}, merged over all mpaths (moduleT shape,
//! so `LTbl`).

use crate::lval::LTbl;
use crate::module_a::{FileA, MpathEntry};

#[derive(Debug, Clone, Default)]
pub struct LocationT {
    location_t: LTbl, // __locationT
}

impl LocationT {
    /// LocationT:new(moduleA)
    pub fn new(_module_a: &[MpathEntry]) -> LocationT {
        todo!("LocationT.lua:new")
    }
    /// LocationT:locationT()
    pub fn location_t(&self) -> &LTbl {
        &self.location_t
    }
    /// LocationT:search(name): (sn, versionStr, fileA); None if not found.
    pub fn search(&self, _name: &str) -> Option<(String, Option<String>, FileA)> {
        todo!("LocationT.lua:search")
    }
}
