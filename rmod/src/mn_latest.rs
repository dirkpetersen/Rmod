//! Port of src/MN_Latest.lua.

use crate::mname::{MName, Step};
use crate::tools::dbg;

/// M.my_name
pub const MY_NAME: &str = "latest";

/// M.steps()
pub fn steps() -> &'static [Step] {
    &[MName::find_latest]
}

/// M.show(self): `latest("sn")`
pub fn show(mname: &mut MName) -> String {
    let sn = mname.sn().unwrap_or_default();
    format!("{}(\"{sn}\")", mname.action_name())
}

/// M.prereq(self)
pub fn prereq(mname: &mut MName) -> Option<String> {
    dbg::start(&["MN_Latest:prereq()"]);
    let sn = mname.sn();
    let mt = crate::frame_stk::FrameStk::singleton().borrow().mt();
    let (status, mt_version) = {
        let mt = mt.borrow();
        sn.as_deref().map(|s| (mt.status(s), mt.version(s))).unwrap_or_default()
    };
    let ok = matches!(status.as_deref(), Some("active") | Some("pending")) && {
        let version = MName::new("load", sn.as_deref().unwrap_or(""), Some("latest"), None, None).version();
        version.is_some() && version == mt_version
    };
    dbg::fini("MN_Latest:prereq");
    if ok {
        None
    } else {
        Some(mname.show())
    }
}
