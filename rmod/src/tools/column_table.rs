//! Port of tools/ColumnTable.lua.

/// Input of ColumnTable: a list of strings, or rows of cells.
#[derive(Debug, Clone)]
pub enum CtTbl {
    D1(Vec<String>),
    D2(Vec<Vec<String>>),
}

/// Ctor table of `ColumnTable:new{...}`.
#[derive(Debug, Clone)]
pub struct ColumnTableArgs {
    pub tbl: CtTbl,
    pub gap: usize,
    /// None: use TermWidth().
    pub width: Option<usize>,
    /// `len = length`: measure without color codes.
    pub color_len: bool,
}

/// ColumnTable: entries laid out in columns that fit the width.
#[derive(Debug, Clone)]
pub struct ColumnTable {
    pub args: ColumnTableArgs,
}

impl ColumnTable {
    /// ColumnTable:new(t)
    pub fn new(_t: ColumnTableArgs) -> ColumnTable {
        todo!("ColumnTable.lua:new")
    }
    /// ColumnTable:build_tbl()
    pub fn build_tbl(&self) -> String {
        todo!("ColumnTable.lua:build_tbl")
    }
}
