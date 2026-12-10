//! Port of src/spider.in.lua.

use crate::cache::CacheTbls;
use crate::lval::LTbl;

pub fn main(_args: Vec<String>) -> i32 {
    todo!("spider.in.lua:main")
}

/// options(): parse args into masterTbl (outputStyle, timestampFn, ...).
fn options(_args: &[String]) {
    todo!("spider.in.lua:options")
}

/// One `-o` output style: l_rptList, l_rptSpiderT, l_rptDbT, ... (interpT).
type Report = fn(tbls: &CacheTbls, timestamp_fn: Option<&str>);

/// interpT: outputStyle name -> report function.
fn report_for(_output_style: &str) -> Option<Report> {
    todo!("spider.in.lua:main interpT")
}

/// l_buildReverseMapT(dbT): path -> module reverse map.
fn l_build_reverse_map_t(_db_t: &LTbl) -> LTbl {
    todo!("spider.in.lua:l_buildReverseMapT")
}

/// softwarePage(dbT): spA for the json/lua software page.
fn software_page(_db_t: &LTbl) -> LTbl {
    todo!("spider.in.lua:softwarePage")
}

/// xmlSoftwarePage(dbT)
fn xml_software_page(_db_t: &LTbl) -> String {
    todo!("spider.in.lua:xmlSoftwarePage")
}
