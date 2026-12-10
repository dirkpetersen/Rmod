//! Port of tools/BeautifulTbl.lua.

/// Ctor table of `BeautifulTbl:new{...}`.
#[derive(Debug, Clone, Default)]
pub struct BeautifulTblArgs {
    pub tbl: Vec<Vec<String>>,
    /// `justifyT`: "Left"/"Right" per column (first letter used).
    pub justify_t: Vec<String>,
    /// `column`: wrap width (0 = no wrap).
    pub column: usize,
    pub wrapped: bool,
    /// `len = length`: measure without color codes.
    pub color_len: bool,
}

/// BeautifulTbl: aligned columns.
#[derive(Debug, Clone)]
pub struct BeautifulTbl {
    pub args: BeautifulTblArgs,
}

impl BeautifulTbl {
    /// BeautifulTbl:new(t)
    pub fn new(_t: BeautifulTblArgs) -> BeautifulTbl {
        todo!("BeautifulTbl.lua:new")
    }
    /// BeautifulTbl:build_tbl()
    pub fn build_tbl(&self) -> String {
        todo!("BeautifulTbl.lua:build_tbl")
    }
}
