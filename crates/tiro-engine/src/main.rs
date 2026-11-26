//! `tiro-engine`: the dictation worker. All of it lives in the library.

fn main() {
    std::process::exit(tiro_engine::run(std::env::args().skip(1)));
}
