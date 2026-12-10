//! (new) Local time and uid from the C library, as C Lua and luaposix use them.
//! No `libc` crate: the few declarations are here (Linux/glibc and macOS share this `struct tm` layout).

use std::ffi::{c_char, c_long};

#[repr(C)]
pub struct Tm {
    pub tm_sec: i32,
    pub tm_min: i32,
    pub tm_hour: i32,
    pub tm_mday: i32,
    pub tm_mon: i32,
    pub tm_year: i32,
    pub tm_wday: i32,
    pub tm_yday: i32,
    pub tm_isdst: i32,
    pub tm_gmtoff: c_long,
    pub tm_zone: *const c_char,
}

impl Tm {
    pub fn zeroed() -> Tm {
        Tm { tm_sec: 0, tm_min: 0, tm_hour: 0, tm_mday: 0, tm_mon: 0, tm_year: 0, tm_wday: 0, tm_yday: 0, tm_isdst: 0, tm_gmtoff: 0, tm_zone: std::ptr::null() }
    }
}

// time_t and c_long are declared as i64 below: refuse 32-bit targets at compile time.
const _: () = assert!(cfg!(target_pointer_width = "64"), "rmod ctime.rs assumes a 64-bit time_t");

extern "C" {
    pub fn mktime(tm: *mut Tm) -> i64;
    fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
    fn strftime(s: *mut c_char, max: usize, fmt: *const c_char, tm: *const Tm) -> usize;
    fn getuid() -> u32;
    fn tzset();
}

fn local_tm(t: i64) -> Option<Tm> {
    let mut tm = Tm::zeroed();
    // SAFETY: valid pointers; localtime_r fills tm or returns null. tzset first:
    // glibc localtime_r reads TZ only once, C Lua's localtime reads it each call.
    (!unsafe { tzset(); localtime_r(&t, &mut tm) }.is_null()).then_some(tm)
}

/// Seconds east of UTC at `t` (omnilua `local_offset_hook`, as omnilua-cli does it).
pub fn local_offset(t: i64) -> i64 {
    local_tm(t).map_or(0, |tm| tm.tm_gmtoff as i64)
}

/// C `strftime(fmt, localtime(t))`.
pub fn local_strftime(fmt: &str, t: i64) -> String {
    let (Some(tm), Ok(f)) = (local_tm(t), std::ffi::CString::new(fmt)) else { return String::new() };
    let mut buf = [0u8; 256];
    // SAFETY: buf is writable for buf.len() bytes; f is NUL-terminated; tm is initialized.
    let n = unsafe { strftime(buf.as_mut_ptr().cast(), buf.len(), f.as_ptr(), &tm) };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

/// Current Unix time in seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// posix.getuid()
pub fn uid() -> u32 {
    // SAFETY: getuid has no preconditions.
    unsafe { getuid() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_time_follows_tz() {
        std::env::set_var("TZ", "PST8PDT");
        assert_eq!(super::local_offset(0), -8 * 3600);
        assert_eq!(super::local_strftime("%H", 0), "16");
        // Lua VM: os.date local vs '!' UTC, os.time round trip, _VERSION kept.
        let lua = crate::lua::host::new_lua();
        let r: String = lua.load(r#"return os.date("%H", 0) .. os.date("!%H", 0) .. os.time{year=1970,month=1,day=1,hour=16} .. _VERSION"#).eval().unwrap();
        assert_eq!(r, "160086400Lua 5.4");
        std::env::set_var("TZ", "UTC");
        assert_eq!(super::local_strftime("%Y_%m_%d_%H", 0), "1970_01_01_00");
        std::env::remove_var("TZ");
    }
}
