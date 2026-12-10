//! Port of src/MN_Latest.lua.

use crate::mname::{MName, Step};

/// M.my_name
pub const MY_NAME: &str = "latest";

/// M.steps()
pub fn steps() -> &'static [Step] {
    &[MName::find_latest]
}

/// M.show(self): `latest("sn")`
pub fn show(_mname: &mut MName) -> String {
    todo!("MN_Latest.lua:show")
}

/// M.prereq(self)
pub fn prereq(_mname: &mut MName) -> Option<String> {
    todo!("MN_Latest.lua:prereq")
}
