//! The pieces a long text reaches a terminal in, and their waits.

use std::time::Duration;
use tiro::insert::{enter_wait, piece_wait, pieces, PIECE_BREAKS, PIECE_UNITS};

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn within(piece: &str) -> bool {
    units(piece) <= PIECE_UNITS && piece.matches('\n').count() <= PIECE_BREAKS && !piece.is_empty()
}

#[test]
fn a_short_text_is_one_piece() {
    assert_eq!(pieces("Revisa el anexo."), ["Revisa el anexo."]);
    assert_eq!(pieces("uno\ndos\ntres"), ["uno\ndos\ntres"]);
    assert!(pieces("").is_empty());
    let full = "a".repeat(PIECE_UNITS);
    assert_eq!(pieces(&full), [full.as_str()]);
}

#[test]
fn a_long_text_is_cut_after_a_space() {
    let text = "palabra ".repeat(200);
    let parts = pieces(&text);
    assert_eq!(parts.len(), 3);
    assert!(parts.iter().all(|p| within(p) && p.ends_with("palabra ") && p.starts_with("palabra")));
    assert_eq!(parts.concat(), text);
}

#[test]
fn a_word_longer_than_a_piece_is_cut_inside() {
    let url = format!("mira https://tiro.dev/{} y dime", "x".repeat(1500));
    let parts = pieces(&url);
    assert!(parts.iter().all(|p| within(p)));
    assert_eq!(parts.concat(), url);
    // A space near the start is no place to cut: the piece would be a word or two.
    assert_eq!(units(parts[0]), PIECE_UNITS);
}

#[test]
fn a_piece_holds_two_line_breaks_at_most() {
    let list = "Tres cosas:\n1. El plazo.\n2. El precio.\n3. La fianza.\n4. La firma.";
    assert_eq!(pieces(list), ["Tres cosas:\n1. El plazo.\n2. El precio.", "\n3. La fianza.\n4. La firma."]);
    assert_eq!(pieces("\n\n\n\n\n"), ["\n\n", "\n\n", "\n"]);
}

#[test]
fn the_pieces_joined_are_the_text() {
    let texts = [
        "á".repeat(1500),
        "😀".repeat(800),
        "línea con eñe y acentos: camión, pingüino.\n".repeat(60),
        format!("{}\n\n{}", "uno dos tres ".repeat(90), "cuatro cinco ".repeat(90)),
        " ".repeat(2000),
    ];
    for text in texts {
        let parts = pieces(&text);
        assert!(parts.iter().all(|p| within(p)), "a piece is too long: {:?}", parts.iter().map(|p| units(p)).collect::<Vec<_>>());
        assert_eq!(parts.concat(), text);
    }
}

#[test]
fn the_waits_grow_with_the_piece() {
    assert_eq!(piece_wait(""), Duration::from_millis(150));
    assert_eq!(piece_wait(&"a".repeat(700)), Duration::from_millis(640));
    assert_eq!(enter_wait(&"a".repeat(650), true), Duration::from_millis(655));
    assert_eq!(enter_wait("hola", true), Duration::from_micros(202_800));
    // Outside a terminal the paste is one message to the app.
    assert_eq!(enter_wait(&"a".repeat(650), false), Duration::from_millis(120));
}

#[test]
fn the_task_runs_tiro_with_the_highest_privileges() {
    let xml = tiro::elevate::task_xml(r"C:\Users\ana & luis\Tiro\Tiro.exe", r"PC\ana");
    for needed in [
        "<RunLevel>HighestAvailable</RunLevel>",
        "<LogonType>InteractiveToken</LogonType>",
        r"<UserId>PC\ana</UserId>",
        // A second launch hands its arguments to the first: the task must start it.
        "<MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>",
        // A task ends after three days and does not start on battery unless told.
        "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
        "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
        "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
        "<Priority>4</Priority>",
        r#"<Command>"C:\Users\ana &amp; luis\Tiro\Tiro.exe"</Command>"#,
    ] {
        assert!(xml.contains(needed), "the task lacks {needed}");
    }
}

#[test]
fn the_arguments_are_handed_over_and_taken_once() {
    use tiro::elevate::{hand_over, take_over};
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("Tiro");
    assert_eq!(take_over(&home), None);
    hand_over(&home, &["--toggle".into()]).unwrap();
    assert_eq!(take_over(&home), Some(vec!["--toggle".to_string()]));
    assert_eq!(take_over(&home), None);
    // A start with no arguments still hands over: the elevated one finds nothing to do.
    hand_over(&home, &[]).unwrap();
    assert_eq!(take_over(&home), Some(vec![]));
}
