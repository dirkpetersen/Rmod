//! Port of proj_mgmt/epoch.in.lua.

pub fn main(_args: Vec<String>) -> i32 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    println!("{}", crate::lval::fmt_num(d.as_secs() as f64 + d.subsec_micros() as f64 * 1.0e-6));
    0
}
