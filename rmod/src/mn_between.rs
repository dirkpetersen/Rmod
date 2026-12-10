//! Port of src/MN_Between.lua (also atleast/atmost).

use crate::mname::{MName, Step};

/// M.my_name
pub const MY_NAME: &str = "between";

/// M.steps()
pub fn steps() -> &'static [Step] {
    &[MName::find_between]
}

/// M.show(self): `between("sn","is","ie")`
pub fn show(_mname: &mut MName) -> String {
    todo!("MN_Between.lua:show")
}

/// M.prereq(self)
pub fn prereq(_mname: &mut MName) -> Option<String> {
    todo!("MN_Between.lua:prereq")
}
