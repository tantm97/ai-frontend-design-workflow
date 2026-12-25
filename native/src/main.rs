//! The `dfw` program: the arguments go to the library, its exit code to the system.

fn main() {
    std::process::exit(dfw::run(std::env::args().skip(1).collect()));
}
