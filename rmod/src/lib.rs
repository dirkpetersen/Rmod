//! Rmod: a Rust port of Lmod. See ../RMOD_DESIGN.md for the module map.
#![allow(clippy::new_without_default)]
// Phase 0 skeleton: most items are stubs not yet called. Remove when ported.
#![allow(dead_code)]

pub mod lval;
pub mod cmd;
pub mod lua;
pub mod mc;
pub mod settarg;
pub mod shells;
pub mod tools;
pub mod cache;
pub mod cmdfuncs;
pub mod collection_file_a;
pub mod colorize;
pub mod configuration;
pub mod convert_sh2mf;
pub mod dir_tree;
pub mod exec;
pub mod frame_stk;
pub mod hook;
pub mod hub;
pub mod load_module_file;
pub mod location_t;
pub mod main_control;
pub mod markdown_detector;
pub mod markdown_processor;
pub mod mn_between;
pub mod mn_exact;
pub mod mn_latest;
pub mod mn_match;
pub mod mname;
pub mod modfuncs;
pub mod module_a;
pub mod mrc;
pub mod mrc_funcs;
pub mod mrc_load;
pub mod mrc_sandbox;
pub mod mt;
pub mod my_config;
pub mod my_globals;
pub mod options;
pub mod pager;
pub mod parse_version;
pub mod pkg;
pub mod print_env_t;
pub mod read_lmodrc;
pub mod spider;
pub mod timer;
pub mod utils;
pub mod var;
pub mod version;
