//! Pastes a text into the window in front the way Tiro does, and says what happened: for
//! measuring a terminal, or the program inside it, without dictating.
//!
//! `cargo run -p tiro --example paste -- <file> [--enter]`, with the target in front (see
//! `tools/probe/paste.ps1`, which brings a window to the front and takes its picture).

use tiro::insert::{self, Key};
use tiro::settings::Settings;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(file) = args.next() else {
        eprintln!("usage: paste <file> [--enter]");
        std::process::exit(2);
    };
    let then = (args.next().as_deref() == Some("--enter")).then_some(Key::Enter);
    let text = std::fs::read_to_string(&file).expect("the text");
    let target = insert::remember();
    let exe = target.and_then(insert::exe_name);
    let class = target.and_then(insert::class_name);
    let st = Settings::default().for_app(exe.as_deref(), class.as_deref());
    let pieces = if st.terminal { insert::pieces(&text).len() } else { 1 };
    let start = std::time::Instant::now();
    let done = insert::insert(target, &text, st.paste_keys, then, st.terminal);
    println!(
        "{done:?} exe={exe:?} class={class:?} terminal={} keys={:?} pieces={pieces} ms={}",
        st.terminal,
        st.paste_keys,
        start.elapsed().as_millis()
    );
}
