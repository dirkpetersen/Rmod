//! Port of settarg/getUname.lua.

/// getUname() result (cached after first call).
#[derive(Clone, Debug, Default)]
pub struct Uname {
    pub os_name: String,
    pub mach_name: String,
    pub mach_family_name: String,
    pub mach_descript: String,
    pub host_name: String,
}

/// getUname()
pub fn get_uname() -> Uname {
    todo!("getUname.lua:getUname")
}
