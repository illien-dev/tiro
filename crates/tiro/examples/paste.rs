//! Pastes a text into the window in front the way Tiro does, and says what happened: for
//! measuring a terminal, or the program inside it, without dictating.
//!
//! `cargo run -p tiro --example paste -- <file> [--enter] [--only <program>]`, with the target in front (see
//! `tools/probe/paste.ps1`, which brings a window to the front and takes its picture).

use tiro::insert::{self, Key};
use tiro::settings::Settings;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(file) = args.next() else {
        eprintln!("usage: paste <file> [--enter] [--only <program>]");
        std::process::exit(2);
    };
    let rest: Vec<String> = args.collect();
    let then = rest.iter().any(|a| a == "--enter").then_some(Key::Enter);
    // The program the window in front must be of: another one is left alone.
    let only = rest.iter().position(|a| a == "--only").and_then(|i| rest.get(i + 1));
    let text = std::fs::read_to_string(&file).expect("the text");
    let target = insert::remember();
    let exe = target.and_then(insert::exe_name);
    if only.is_some_and(|only| exe.as_deref().is_none_or(|exe| !exe.eq_ignore_ascii_case(only))) {
        println!("Not pasted: the window in front is of {exe:?}");
        std::process::exit(1);
    }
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
