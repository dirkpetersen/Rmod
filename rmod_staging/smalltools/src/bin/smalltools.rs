// Test harness only: run one tool as a real process. Usage: smalltools <tool> args...
use rmod_smalltools::*;

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let tool = if a.is_empty() { String::new() } else { a.remove(0) };
    let rc = match tool.as_str() {
        "addto" => addto_main(a),
        "clearLMOD_cmd" => clear_lmod_cmd_main(a),
        "epoch" => epoch_main(a),
        "ml_cmd" => ml_cmd_main(a),
        _ => { eprintln!("unknown tool: {tool}"); 2 }
    };
    std::process::exit(rc);
}
