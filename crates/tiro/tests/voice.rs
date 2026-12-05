use tiro::insert::Key;
use tiro::settings::{PasteKeys, Polish, Settings};
use tiro::voice::{
    breaks, correction, dictionary_list, dictionary_text, edit, ends_dictation, fillers, order, replace, said, snippet,
    snippet_list, snippet_text, tail_key, teach, terms, Said,
};

const DICT: &str = "Claude=clawed|cloud code\nWispr Flow=whisper flow\nTiro\n";

#[test]
fn the_dictionary_writes_a_term_where_it_was_heard() {
    assert_eq!(replace("le pedí a Clawed que usara whisper Flow.", DICT), "le pedí a Claude que usara Wispr Flow.");
    // Whole words only, and words in a row only.
    assert_eq!(replace("clawedia, whisper, flow", DICT), "clawedia, whisper, flow");
    assert_eq!(replace("sin cambios", ""), "sin cambios");
}

#[test]
fn the_vocabulary_screen_reads_and_writes_the_same_text() {
    let list = dictionary_list(DICT);
    assert_eq!(list[0], ("Claude".to_string(), vec!["clawed".to_string(), "cloud code".to_string()]));
    assert_eq!(list[2], ("Tiro".to_string(), vec![]));
    assert_eq!(dictionary_text(&list), DICT.trim_end());
    let s = "mi correo => ana@example.com\nfirma => Saludos,\\nAna";
    let texts = snippet_list(s);
    assert_eq!(texts[1], ("firma".to_string(), "Saludos,\nAna".to_string()));
    assert_eq!(snippet_text(&texts), s);
    // A space or a line break being typed at the end stays.
    let typing = vec![("mi ".to_string(), "Saludos,\n".to_string()), (String::new(), String::new())];
    assert_eq!(snippet_list(&snippet_text(&typing)), typing);
    assert_eq!(snippet("firma", &snippet_text(&texts)).as_deref(), Some("Saludos,\nAna"));
}

#[test]
fn a_snippet_is_the_whole_dictation() {
    let s = "mi correo => ana@example.com\nfirma => Saludos,\\nAna";
    assert_eq!(snippet("Mi correo.", s).as_deref(), Some("ana@example.com"));
    assert_eq!(snippet("firma", s).as_deref(), Some("Saludos,\nAna"));
    assert_eq!(snippet("escribe mi correo", s), None);
    assert_eq!(snippet("", s), None);
}

#[test]
fn an_order_is_the_whole_dictation() {
    assert_eq!(order("Pulsa Enter."), Some(Key::Enter));
    assert_eq!(order("deshaz eso"), Some(Key::Undo));
    assert_eq!(order("Selecciona todo"), Some(Key::SelectAll));
    assert_eq!(order("quiero que pulses enter"), None);
    assert_eq!(order(""), None);
}

#[test]
fn enter_said_at_the_end_is_pressed_after_the_text() {
    assert_eq!(tail_key("Hola, equipo. Pulsa Enter."), ("Hola, equipo.".into(), Some(Key::Enter)));
    assert_eq!(tail_key("revisa el login, presiona enter"), ("revisa el login".into(), Some(Key::Enter)));
    assert_eq!(tail_key("pulsa enter para seguir"), ("pulsa enter para seguir".into(), None));
}

#[test]
fn a_spoken_break_breaks_the_paragraph() {
    assert_eq!(breaks("Hola a todos. Punto y aparte. mañana seguimos"), "Hola a todos.\n\nMañana seguimos");
    assert_eq!(breaks("primero, salto de línea, segundo"), "primero\nSegundo");
    assert_eq!(breaks("una nueva línea de negocio"), "una nueva línea de negocio");
}

fn settings(dictionary: &str, snippets: &str, keys: bool) -> Settings {
    Settings { dictionary: dictionary.into(), snippets: snippets.into(), voice_keys: keys, ..Settings::default() }
}

#[test]
fn a_dictation_becomes_text_a_key_or_both() {
    let on = settings("", "", true);
    assert_eq!(said("pulsa enter", None, &on), Said::Order(Key::Enter));
    // With the spoken keys off it is text like any other.
    assert_eq!(
        said("pulsa enter", None, &settings("", "", false)),
        Said::Text { text: "pulsa enter".into(), raw: None, then: None }
    );
    assert_eq!(
        said("dile a clawed que sí pulsa enter", Some("Dile a Clawed que sí. Pulsa Enter."), &settings(DICT, "", true)),
        Said::Text {
            text: "Dile a Claude que sí.".into(),
            raw: Some("dile a Claude que sí".into()),
            then: Some(Key::Enter)
        }
    );
    // The polish dropped the order's words: what was heard still presses the key.
    assert_eq!(
        said("hola pulsa enter", Some("Hola."), &on),
        Said::Text { text: "Hola.".into(), raw: Some("hola".into()), then: Some(Key::Enter) }
    );
    assert_eq!(
        said("firma", Some("Firma."), &settings("", "firma => Saludos", true)),
        Said::Text { text: "Saludos".into(), raw: None, then: None }
    );
    // The words that ended the dictation are not part of it.
    assert_eq!(
        said("nos vemos mañana fin del dictado", None, &on),
        Said::Text { text: "nos vemos mañana".into(), raw: None, then: None }
    );
    assert!(ends_dictation("nos vemos mañana. Fin del dictado."));
    assert!(!ends_dictation("al fin del dictado le falta"));
}

#[test]
fn a_text_without_polish_loses_its_fillers_unless_asked_as_it_is() {
    assert_eq!(fillers("Eh, bueno quiero, um, que revises eh el login."), "Bueno quiero, que revises el login.");
    assert_eq!(fillers("yo yo yo creo que no no"), "yo creo que no no");
    assert_eq!(fillers("termina así eh."), "termina así.");
    let mut st = settings("", "", true);
    assert_eq!(said("eh hola", None, &st), Said::Text { text: "Hola".into(), raw: None, then: None });
    st.polish = Polish::Off;
    assert_eq!(said("eh hola", None, &st), Said::Text { text: "eh hola".into(), raw: None, then: None });
}

#[test]
fn a_term_is_written_where_something_all_but_it_was_said() {
    assert_eq!(replace("uso whisper flow y paraket a diario", "Wispr Flow\nParakeet"), "uso Wispr Flow y Parakeet a diario");
    // A short term is never guessed at, and another word is left alone.
    assert_eq!(replace("un tiró al aire y mañana", "Tiro\nMariana"), "un tiró al aire y mañana");
    assert_eq!(replace("Parakeet", "Parakeet"), "Parakeet");
}

#[test]
fn the_engine_gets_the_dictionary_and_the_window_s_words() {
    assert_eq!(
        terms(DICT, Some("voice.rs - tiro - Visual Studio Code")),
        ["Claude=clawed|cloud code", "Wispr Flow=whisper flow", "Tiro", "voice.rs", "Visual", "Studio", "Code"]
    );
    assert!(terms("", None).is_empty());
}

#[test]
fn a_word_put_right_in_the_review_is_offered_for_the_dictionary() {
    assert_eq!(correction("le pedí a clawed que sí", "le pedí a Claude que sí"), Some(("clawed".into(), "Claude".into())));
    assert_eq!(correction("uso whisper flow hoy", "uso Wispr Flow hoy"), Some(("whisper flow".into(), "Wispr Flow".into())));
    // Another word chosen, a sentence written anew, or only its case: nothing to learn.
    assert_eq!(correction("nos vemos el martes", "nos vemos el jueves"), None);
    assert_eq!(correction("hola qué tal", "buenas tardes a todos ustedes"), None);
    assert_eq!(correction("hola claude", "hola Claude"), None);
    assert_eq!(teach("Tiro\nClaude=clawed", "claude", "cloud"), "Tiro\nClaude=clawed|cloud");
    assert_eq!(teach("Tiro", "Tiro", "tyro"), "Tiro=tyro");
    assert_eq!(teach("", "Wispr", "whisper"), "Wispr=whisper");
}

#[test]
fn a_simple_change_needs_no_model() {
    assert_eq!(edit("Nos vemos el martes.", "Cambia martes por jueves.").as_deref(), Some("Nos vemos el jueves."));
    assert_eq!(edit("call me on monday", "replace on monday with Tuesday at 5").as_deref(), Some("call me Tuesday at 5"));
    assert_eq!(edit("hola", "en mayúsculas").as_deref(), Some("HOLA"));
    assert_eq!(edit("Nos vemos el martes.", "hazlo más corto"), None);
    assert_eq!(edit("Nos vemos el martes.", "cambia lunes por jueves"), None);
}

#[test]
fn an_app_has_its_own_settings() {
    let mut s = Settings::default();
    s.apps = "Code: sin pulir, enter\nWindowsTerminal.exe: ctrl+shift+v, sin revisar".into();
    let code = s.for_app(Some("code"), None);
    assert_eq!((code.polish, code.auto_submit, code.confirm), (Polish::Off, true, true));
    let term = s.for_app(Some("windowsterminal"), None);
    assert_eq!((term.paste_keys, term.confirm, term.polish), (PasteKeys::CtrlShiftV, false, Polish::Clean));
    assert_eq!(s.for_app(Some("notepad"), None), s);
    assert_eq!(s.for_app(None, None), s);
}

#[test]
fn the_rules_of_an_app_are_written_in_english_too() {
    let mut s = Settings::default();
    s.apps = "Code: raw, enter, no review\nslack: formatted, no enter\nmail: clean, review".into();
    s.auto_submit = true;
    s.confirm = false;
    let code = s.for_app(Some("code"), None);
    assert_eq!((code.polish, code.auto_submit, code.confirm), (Polish::Off, true, false));
    let slack = s.for_app(Some("slack"), None);
    assert_eq!((slack.polish, slack.auto_submit), (Polish::Format, false));
    let mail = s.for_app(Some("mail"), None);
    assert_eq!((mail.polish, mail.confirm), (Polish::Clean, true));
}

#[test]
fn a_known_terminal_brings_its_paste_keys() {
    use tiro::settings::terminal_keys;
    assert_eq!(terminal_keys(Some("alacritty"), None), Some(PasteKeys::CtrlShiftV));
    assert_eq!(terminal_keys(Some("WindowsTerminal.exe"), None), Some(PasteKeys::CtrlShiftV));
    assert_eq!(terminal_keys(Some("wezterm-gui"), None), Some(PasteKeys::CtrlShiftV));
    assert_eq!(terminal_keys(Some("mintty"), None), Some(PasteKeys::ShiftInsert));
    // The classic console's program is the shell in it: its window's class says what it is.
    assert_eq!(terminal_keys(Some("cmd"), Some("ConsoleWindowClass")), Some(PasteKeys::CtrlV));
    assert_eq!(terminal_keys(Some("iTerm2"), None), Some(PasteKeys::CtrlShiftV));
    assert_eq!(terminal_keys(Some("notepad"), Some("Notepad")), None);
    assert_eq!(terminal_keys(None, None), None);

    let s = Settings::default();
    let term = s.for_app(Some("alacritty"), Some("Window Class"));
    assert_eq!((term.terminal, term.paste_keys), (true, PasteKeys::CtrlShiftV));
    let console = s.for_app(Some("powershell"), Some("ConsoleWindowClass"));
    assert_eq!((console.terminal, console.paste_keys), (true, PasteKeys::CtrlV));
    assert!(!s.for_app(Some("notepad"), Some("Notepad")).terminal);
}

#[test]
fn the_line_of_an_app_wins_over_the_table() {
    let mut s = Settings::default();
    s.apps = "alacritty: shift+insert\nmintty: sin terminal, ctrl+v\nWindowsTerminal: no terminal".into();
    let a = s.for_app(Some("alacritty"), None);
    assert_eq!((a.terminal, a.paste_keys), (true, PasteKeys::ShiftInsert));
    let m = s.for_app(Some("mintty"), None);
    assert_eq!((m.terminal, m.paste_keys), (false, PasteKeys::CtrlV));
    assert!(!s.for_app(Some("windowsterminal"), None).terminal);
}

#[test]
fn an_app_can_be_called_a_terminal() {
    let mut s = Settings::default();
    s.paste_keys = PasteKeys::CtrlShiftV;
    s.apps = "Code: terminal\nargoz-app: terminal, shift+insert".into();
    let code = s.for_app(Some("code"), None);
    // Its keys stay the owner's: the table knows none for it.
    assert_eq!((code.terminal, code.paste_keys), (true, PasteKeys::CtrlShiftV));
    let argoz = s.for_app(Some("argoz-app"), None);
    assert_eq!((argoz.terminal, argoz.paste_keys), (true, PasteKeys::ShiftInsert));
}

#[test]
fn what_the_target_is_never_reaches_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let term = Settings::default().for_app(Some("alacritty"), None);
    assert!(term.terminal);
    term.save(&path).unwrap();
    assert!(!std::fs::read_to_string(&path).unwrap().contains("terminal"));
    let back = Settings::load(&path);
    assert!(!back.terminal && !back.elevated);
    // Settings written before there was a start as administrator.
    std::fs::write(&path, "{}").unwrap();
    assert!(!Settings::load(&path).elevated);
}

#[test]
fn the_raw_shortcut_is_the_main_one_with_one_more_modifier() {
    let mut s = Settings::default();
    s.shortcut = "ctrl+alt+space".into();
    assert_eq!(s.raw_keys(), "ctrl+alt+shift+space");
    s.shortcut = "ctrl+shift+f12".into();
    assert_eq!(s.raw_keys(), "ctrl+shift+alt+f12");
    // Where Caps Lock dictates, Shift with it dictates without the polish.
    let raw = if tiro::settings::CAPS_LOCK { "shift+capslock" } else { "ctrl+shift+alt+f12" };
    assert_eq!(s.raw_dictate_keys(), raw);
}

fn joined(pieces: &[tiro::voice::Piece]) -> String {
    use tiro::voice::Piece;
    pieces
        .iter()
        .map(|p| match p {
            Piece::Same(s) => s.as_str(),
            Piece::Change { new, .. } => new.as_str(),
        })
        .collect()
}

#[test]
fn a_change_shows_the_words_that_went_and_those_that_came() {
    use tiro::voice::{changes, Piece};
    let before = "Hola Marta, te confirmo que la reunión del jueves pasa a las diez y media.";
    let after = "Hola Marta, te confirmo que la reunión del viernes pasa a las diez y media. Llevaré el informe impreso.";
    let pieces = changes(before, after).unwrap();
    assert_eq!(
        pieces,
        vec![
            Piece::Same("Hola Marta, te confirmo que la reunión del ".into()),
            Piece::Change { old: "jueves ".into(), new: "viernes ".into() },
            Piece::Same("pasa a las diez y media. ".into()),
            Piece::Change { old: String::new(), new: "Llevaré el informe impreso.".into() },
        ]
    );
    assert_eq!(joined(&pieces), after);
}

#[test]
fn words_taken_out_are_a_change_to_nothing() {
    use tiro::voice::{changes, Piece};
    let pieces = changes("nos vemos el lunes por la tarde", "nos vemos el lunes").unwrap();
    assert_eq!(
        pieces,
        vec![
            Piece::Same("nos vemos el lunes".into()),
            Piece::Change { old: "por la tarde".into(), new: String::new() },
        ]
    );
    assert_eq!(changes("igual", "igual").unwrap(), vec![Piece::Same("igual".into())]);
    assert_eq!(joined(&changes("", "algo nuevo").unwrap()), "algo nuevo");
}

#[test]
fn a_rewrite_too_long_to_compare_is_not_animated() {
    let a: String = (0..500).map(|i| format!("a{i} ")).collect();
    let b: String = (0..500).map(|i| format!("b{i} ")).collect();
    assert!(tiro::voice::changes(&a, &b).is_none());
    // The ends both share do not count: a long text with one word changed is compared.
    let c = a.replacen("a250 ", "z ", 1);
    assert_eq!(joined(&tiro::voice::changes(&a, &c).unwrap()), c);
}

#[test]
fn a_change_plays_place_by_place_selecting_what_goes_and_typing_what_comes() {
    use tiro::ui::change::{first, next, segs, Frame, Look, Step};
    let before = "nos vemos el jueves a las diez.";
    let after = "nos vemos el viernes a las diez. Llevo el informe.";
    let pieces = tiro::voice::changes(before, after).unwrap();
    let mut f = first(&pieces).unwrap();
    assert_eq!(f.step, Step::Mark);
    // Marked: the word that goes in the edit colour, a caret where words will come.
    let looks = |f: Frame| segs(&pieces, f).into_iter().map(|s| (s.text, s.look)).collect::<Vec<_>>();
    assert!(looks(f).contains(&("jueves".into(), Look::Marked)));
    assert!(looks(f).contains(&(String::new(), Look::Waiting)));
    let mut steps = vec![f.step];
    let mut waited = 0;
    while let Some((n, ms)) = next(&pieces, f) {
        assert!(ms > 0, "every step waits a moment");
        waited += ms;
        if n.step == Step::Gone {
            // Where "jueves" was, only a caret.
            assert!(looks(n).contains(&(String::new(), Look::Caret)));
            assert!(!looks(n).iter().any(|(t, _)| t == "jueves"));
        }
        f = n;
        steps.push(f.step);
    }
    assert_eq!(steps[1], Step::Select(1));
    assert!(steps.contains(&Step::Gone) && steps.contains(&Step::Wait));
    assert_eq!(steps.last(), Some(&Step::Done));
    // Seen, but not slow: under five seconds for this one.
    assert!(waited > 2000 && waited < 5000, "{waited}");
    // At the end the text is the one after, the new words lit.
    let end = segs(&pieces, f);
    let words: Vec<&str> = end.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(words.join(" "), after);
    assert!(end.iter().any(|s| s.text == "viernes" && s.look == Look::Added));
}

#[test]
fn a_change_to_a_long_text_shows_at_once() {
    use tiro::ui::change::worth_playing;
    assert!(worth_playing("nos vemos el viernes a las diez."));
    let long: String = (0..200).map(|i| format!("palabra{i} ")).collect();
    assert!(!worth_playing(&long));
}
