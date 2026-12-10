//! Port of src/MN_Between.lua (also atleast/atmost).

use crate::mname::{MName, RangeOp, Step};
use crate::parse_version::parse_version;

/// M.my_name
pub const MY_NAME: &str = "between";

/// M.steps()
pub fn steps() -> &'static [Step] {
    &[MName::find_between]
}

/// M.show(self): `between("sn","is","ie")`
pub fn show(mname: &mut MName) -> String {
    let nm = mname.sn().unwrap_or_else(|| mname.user_name());
    let mut s = format!("{}(\"{nm}\"", mname.action_name());
    for r in mname.show_range.iter().flatten() {
        s += &format!(",\"{r}\"");
    }
    s + ")"
}

/// M.prereq(self)
pub fn prereq(mname: &mut MName) -> Option<String> {
    let sn = mname.sn();
    let mt = crate::frame_stk::FrameStk::singleton().borrow().mt();
    let (status, version) = {
        let mt = mt.borrow();
        sn.as_deref().map(|s| (mt.status(s), mt.version(s))).unwrap_or_default()
    };
    if !matches!(status.as_deref(), Some("active") | Some("pending")) {
        return Some(mname.show());
    }
    let p_v = version.as_deref().map_or(" ".to_string(), parse_version);
    let lower = mname.is.as_deref().map_or(" ".to_string(), parse_version);
    let upper = mname.ie.as_deref().map_or("~".to_string(), parse_version);
    let f = |op: RangeOp, a: &str, b: &str| if op == RangeOp::Le { a <= b } else { a < b };
    if f(mname.range_fn_a[0], &lower, &p_v) && f(mname.range_fn_a[1], &p_v, &upper) {
        return None;
    }
    Some(mname.show())
}
