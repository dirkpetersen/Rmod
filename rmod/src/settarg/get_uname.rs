//! Port of settarg/getUname.lua.

use crate::settarg::cmd_line_options::option_tbl;
use crate::tools::capture::capture;
use crate::tools::column_table::is_space;

/// getUname() result.
#[derive(Clone, Debug, Default)]
pub struct Uname {
    pub os_name: String,
    pub mach_name: String,
    pub mach_family_name: String,
    pub mach_descript: String,
    pub host_name: String,
}

thread_local! {
    static S_UNAME: std::cell::OnceCell<Uname> = const { std::cell::OnceCell::new() };
}

/// getUname() (cached after the first call).
pub fn get_uname() -> Uname {
    S_UNAME.with(|u| u.get_or_init(l_get_uname).clone())
}

/// uname, /proc/cpuinfo and `hostname -f`; honours
/// --generic_arch, --no_cpu_model and --no_grouping.
fn l_get_uname() -> Uname {
    let o = option_tbl().borrow().clone();
    let u = capture("uname -s -r -m 2>/dev/null", None).0;
    let mut it = u.split_whitespace();
    let (sysname, release, machine) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
    let os = sysname.replace([' ', '/'], "_");
    let (mut mach_name, mut mach_descript, mut mach_family) = (machine.to_string(), machine.to_string(), machine.to_string());
    let i86 = machine.len() == 4 && machine.starts_with('i') && machine.ends_with("86") && (b'3'..=b'6').contains(&machine.as_bytes()[1]);
    if o.generic_arch {
        mach_name = "_generic".into();
        mach_descript = "generic".into();
        mach_family = "generic".into();
    } else if os == "Linux" && (machine == "x86_64" || i86) && !o.no_cpu_model {
        let (mut cpu_family, mut model, mut count, mut avx2) = (String::new(), String::new(), 0, false);
        let after_colon = |l: &str| l.rfind(':').map(|i| l[i + 1..].trim_start_matches(is_space).to_string()).unwrap_or_default();
        let hex = |s: String| format!("{:02x}", s.trim().parse::<u64>().unwrap_or(0));
        for line in std::fs::read_to_string(crate::tools::bytes::path("/proc/cpuinfo")).unwrap_or_default().lines() {
            let l = line.trim_start_matches(' ');
            if l.starts_with("cpu family") {
                cpu_family = hex(after_colon(line));
            } else if l.starts_with("model name") {
                mach_descript = after_colon(line);
            } else if l.starts_with("model") {
                model = hex(after_colon(line));
            } else if l.starts_with("flags") {
                avx2 = line.contains("avx2");
            } else {
                continue;
            }
            count += 1;
            if count > 3 {
                break;
            }
        }
        if avx2 && !o.no_grouping {
            model = "avx2".into();
        }
        mach_name = format!("{mach_name}_{cpu_family}_{model}");
    }
    Uname {
        os_name: format!("{os}-{release}"),
        mach_descript,
        mach_name,
        mach_family_name: mach_family,
        host_name: capture("hostname -f 2>/dev/null", None).0.chars().filter(|c| !is_space(*c)).collect(),
    }
}
