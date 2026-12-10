//! Port of src/MN_Exact.lua.

use crate::mname::{MName, Step};

/// M.my_name
pub const MY_NAME: &str = "exact";

/// M.steps()
pub fn steps() -> &'static [Step] {
    &[MName::find_exact_match, MName::find_exact_match_meta_module]
}
