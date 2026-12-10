//! Port of src/DirTree.lua.
//!
//! Walks each mpath. dirT = {fileT, dirT, defaultT, defaultA} is the raw
//! tree that ModuleA groups into moduleT, so it stays `LTbl`.

use crate::lval::LTbl;

/// One dirA element: {mpath, dirT, brokenA}.
#[derive(Debug, Clone, Default)]
pub struct DirEntry {
    pub mpath: String,
    pub dir_t: LTbl,
    /// brokenA entries {fullName, fn, mpath, barefn, issue}; None if empty.
    pub broken_a: Option<Vec<LTbl>>,
}

#[derive(Debug, Clone, Default)]
pub struct DirTree {
    dir_a: Vec<DirEntry>, // __dirA
}

impl DirTree {
    /// DirTree:new(mpathA)
    pub fn new(_mpath_a: &[String]) -> DirTree {
        todo!("DirTree.lua:new")
    }
    /// DirTree:dirA()
    pub fn dir_a(&self) -> &[DirEntry] {
        &self.dir_a
    }
}
