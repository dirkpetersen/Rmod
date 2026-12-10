fn main() {
    std::process::exit(rmod_sh2mf::main_with_args(std::env::args().skip(1).collect()));
}
