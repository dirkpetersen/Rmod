//! Port of settarg/settarg_cmd.in.lua.

use crate::lval::{array, LVal};
use crate::settarg::base_shell::build;
use crate::settarg::build_target::BuildTarget;
use crate::settarg::cmd_line_options::{option_tbl, options};
use crate::settarg::stt::STT;
use crate::settarg::{modify_path::modify_path, output::output, version};
use crate::tools::serialize_tbl::{serialize_tbl, Opts};

/// main(): writes shell code to stdout and messages to stderr; returns the exit status.
pub fn main(args: Vec<String>) -> i32 {
    crate::my_globals::init_cosmic();
    options(&args);
    let o = option_tbl().borrow().clone();
    for (i, s) in o.pargs.iter().enumerate() {
        if s.contains(crate::tools::column_table::is_space) {
            eprint!("Error: Argument #{} has spaces in it: \"{s}\"\n", i + 1);
            return 1;
        }
    }
    if o.cmd_help {
        eprint!("Lmod settarg {}\n{}\n", version::name(), o.cmd_help_msg);
        return 0;
    }
    if o.version {
        eprint!("Lmod settarg {}\n", version::name());
        return 0;
    }
    let shell = build(&o.shell);
    BuildTarget::exec(&*shell);
    let o = option_tbl().borrow().clone();

    if o.report {
        let w = |name: &str, v: LVal| {
            let opts = Opts { name: Some(name.into()), indent: Some(String::new()), ..Default::default() };
            eprint!("{}\n", serialize_tbl(&opts, &v));
        };
        let arr = |a: &[String]| LVal::Tbl(array(a.iter().map(|s| s.as_str().into())));
        w("SettargConfigFnA", arr(&o.sttg_conf_fn_a));
        w("BuildScenarioTbl", LVal::Tbl(o.build_scenario_tbl.clone()));
        w("HostnameTbl", LVal::Tbl(o.host_tbl.clone()));
        w("ModuleTbl", LVal::Tbl(o.module_tbl.clone()));
        w("TargetList", arr(&o.target_list));
        w("SettargDirTemplate", LVal::Tbl(o.settarg_dir_tmpl.clone()));
        w("TitleTbl", LVal::Tbl(o.title_tbl.clone()));
        eprint!("TargPathLoc = \"{}\"\n", o.targ_path_loc.clone().unwrap_or_default());
        return 0;
    }
    if o.stt {
        eprint!("{}\n", STT::stt().borrow().serialize_tbl(true));
    }
    modify_path();
    output(&*shell);
    0
}
