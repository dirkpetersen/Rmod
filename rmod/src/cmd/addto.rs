//! Port of src/addto.in.lua.

pub fn main(_args: Vec<String>) -> i32 {
    todo!("addto.in.lua:main")
}

/// myInsert(appendFlg, existFlg, maxIdx): index for a new entry, None to skip (missing dir).
fn my_insert(_append: bool, _exist: bool, _max_idx: i64, _idx: i64, _path: &str) -> Option<i64> {
    todo!("addto.in.lua:myInsert")
}

/// myClean(cleanFlg): normalize one path, None for "".
fn my_clean(_clean: bool, _path: &str) -> Option<String> {
    todo!("addto.in.lua:myClean")
}
