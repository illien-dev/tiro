//! The improver against the benchmark it was settled on: every text of
//! `docs/reports/improve-bench-data`, with the answers the model gave there, must come out of
//! the Rust as it came out of the Python (`fixture.py` writes `data/improve.json`).

use tiro_engine::improve::{
    accept, candidates, improve, key, lang_of, lost_constraints, new_numbers, pick_by_sound,
    pieces, protect, protect_heard, restore, split_pool, tier_of, veto, Ask, Lang, Role, Tier,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Recorded {
    system: String,
    turns: Vec<(String, String)>,
    max_tokens: u32,
    answer: String,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    text: String,
    pool: Vec<String>,
    heard: Vec<(String, Vec<String>)>,
    typed: bool,
    asks: Vec<Recorded>,
    #[serde(rename = "final")]
    expected: String,
    vetoed: Vec<(String, String)>,
    repaired: bool,
}

fn cases() -> Vec<Case> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/improve.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn every_recorded_answer_gives_the_text_the_benchmark_scored() {
    let cases = cases();
    assert!(cases.len() >= 190, "the fixture has {} cases", cases.len());
    let mut wrong = Vec::new();
    for case in &cases {
        let mut next = 0;
        let mut ask = |ask: &Ask| -> Result<String, String> {
            let recorded = case
                .asks
                .get(next)
                .ok_or_else(|| format!("{}: asked more than {} times", case.id, case.asks.len()))?;
            next += 1;
            let turns: Vec<(String, String)> = ask
                .turns
                .iter()
                .map(|(role, content)| {
                    let role = match role {
                        Role::User => "user",
                        Role::Assistant => "assistant",
                    };
                    (role.to_string(), content.clone())
                })
                .collect();
            if ask.system != recorded.system {
                return Err(format!("{}: another system prompt at ask {next}", case.id));
            }
            if turns != recorded.turns {
                return Err(format!("{}: other turns at ask {next}", case.id));
            }
            if ask.max_tokens != recorded.max_tokens {
                return Err(format!(
                    "{}: {} tokens, not {}",
                    case.id, ask.max_tokens, recorded.max_tokens
                ));
            }
            Ok(recorded.answer.clone())
        };
        match improve(&case.text, &case.pool, &case.heard, case.typed, true, &mut ask) {
            Err(e) => wrong.push(e),
            Ok(done) => {
                if next != case.asks.len() {
                    wrong.push(format!(
                        "{}: asked {next} times, not {}",
                        case.id,
                        case.asks.len()
                    ));
                }
                if done.text != case.expected {
                    wrong.push(format!(
                        "{}: text differs\n  got  {:?}\n  want {:?}",
                        case.id, done.text, case.expected
                    ));
                }
                if done.vetoed != case.vetoed {
                    wrong.push(format!(
                        "{}: undone {:?}, not {:?}",
                        case.id, done.vetoed, case.vetoed
                    ));
                }
                if done.repaired != case.repaired {
                    wrong.push(format!("{}: repaired {}", case.id, done.repaired));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

#[test]
fn tiers_follow_the_word_count() {
    assert_eq!(tier_of("sí, hazlo"), Tier::Skip);
    assert_eq!(tier_of("uno dos tres"), Tier::Skip);
    assert_eq!(tier_of("uno dos tres cuatro"), Tier::Short);
    assert_eq!(tier_of(&"palabra ".repeat(40)), Tier::Short);
    assert_eq!(tier_of(&"palabra ".repeat(41)), Tier::Medium);
    assert_eq!(tier_of(&"palabra ".repeat(150)), Tier::Medium);
    assert_eq!(tier_of(&"palabra ".repeat(151)), Tier::Long);
    // A marker is not a word.
    assert_eq!(tier_of("mira ⟦1⟧ y ⟦2⟧"), Tier::Skip);
}

#[test]
fn code_images_links_and_chips_go_behind_markers_and_come_back() {
    let text = "en @app/lib/ui/composer.dart `cargo test -p x` falla, ver https://example.com/a?b=1. [Image: .argoz/pastes/1.png]\n```rust\nlet x = 1;\n```";
    let (masked, items) = protect(text);
    assert_eq!(masked, "en ⟦1⟧ ⟦2⟧ falla, ver ⟦3⟧. ⟦4⟧\n⟦5⟧");
    assert_eq!(
        items,
        [
            "@app/lib/ui/composer.dart",
            "`cargo test -p x`",
            "https://example.com/a?b=1",
            "[Image: .argoz/pastes/1.png]",
            "```rust\nlet x = 1;\n```"
        ]
    );
    assert_eq!(restore(&masked, &items).as_deref(), Some(text));
    // An address is not a chip, and a lone backtick protects nothing.
    assert_eq!(
        protect("escribe a ana@example.com y usa ` aquí").1,
        Vec::<String>::new()
    );
}

#[test]
fn a_marker_lost_repeated_or_invented_restores_nothing() {
    let items = vec!["`a`".to_string(), "`b`".to_string()];
    assert_eq!(
        restore("usa ⟦2⟧ y ⟦1⟧", &items).as_deref(),
        Some("usa `b` y `a`")
    );
    assert_eq!(restore("usa ⟦1⟧", &items), None);
    assert_eq!(restore("usa ⟦1⟧ y ⟦1⟧ y ⟦2⟧", &items), None);
    assert_eq!(restore("usa ⟦1⟧, ⟦2⟧ y ⟦3⟧", &items), None);
}

#[test]
fn a_taught_name_replaces_what_it_is_heard_as() {
    let pool = vec![
        "Wispr Flow=whisper flow|whisperflow".to_string(),
        "Argoz = argos".to_string(),
        "Muninn".to_string(),
    ];
    let (terms, heard) = split_pool(&pool);
    assert_eq!(terms, ["Wispr Flow", "Argoz", "Muninn"]);
    let mut items = Vec::new();
    let masked = protect_heard("pásalo por Whisper Flow y dile a argos", &mut items, &heard);
    assert_eq!(masked, "pásalo por ⟦1⟧ y dile a ⟦2⟧");
    assert_eq!(items, ["Wispr Flow", "Argoz"]);
    // Whole words only: "argos" inside another word stays.
    let mut items = Vec::new();
    assert_eq!(
        protect_heard("los largos y argosa", &mut items, &heard),
        "los largos y argosa"
    );
    assert!(items.is_empty());
}

#[test]
fn a_spanish_and_an_english_spelling_of_one_name_sound_the_same() {
    assert_eq!(key("doquer"), key("Docker"));
    assert_eq!(key("ribber pod"), key("Riverpod"));
    assert_eq!(key("tokyo"), key("Tokio"));
    assert_eq!(key("guit"), key("Git"));
    assert_ne!(key("rail"), key("Rails"));
}

#[test]
fn candidates_are_the_names_that_sound_like_what_was_said() {
    let terms = |text: &str| candidates(&[], text, false);
    assert_eq!(terms("el contenedor de doquer no levanta"), ["Docker"]);
    assert_eq!(
        terms("migra el estado a ribber pod en la app de flater"),
        ["Flutter", "Riverpod"]
    );
    assert_eq!(terms("corre pie test con la bandera verbose"), ["pytest"]);
    assert!(terms("el cuerpo viene en llamol y no en json").contains(&"YAML".to_string()));
    // A short name is not guessed at, and a common word is not a name.
    assert!(!terms("cuando colapso el sidebar al rail").contains(&"Rails".to_string()));
    assert!(!terms("dime si ya terminó").contains(&"CI".to_string()));
    // The project's own terms come first, by sound too, without their extension.
    let pool = vec!["worktree_head.dart".to_string(), "views.dart".to_string()];
    assert_eq!(
        candidates(&pool, "abre el archivo worktri head punto dart", false)[0],
        "worktree_head.dart"
    );
    // A typed text was not misheard: only the project's terms.
    assert_eq!(
        candidates(&[], "el contenedor de doquer no levanta", true),
        Vec::<String>::new()
    );
    assert!(
        pick_by_sound(&[("Muninn".into(), vec![])], "la sesión de munin", 8)
            .contains(&"Muninn".to_string())
    );
}

#[test]
fn language_is_told_by_the_function_words() {
    assert_eq!(
        lang_of("el build de docker falla en el paso de seeding"),
        Lang::Es
    );
    assert_eq!(
        lang_of("the cache should expire after ten minutes"),
        Lang::En
    );
    assert_eq!(
        lang_of("usa el hot reload y el file watcher del pubspec"),
        Lang::Es
    );
}

#[test]
fn an_answer_that_is_not_the_same_message_is_refused() {
    let said = "eh corre los tests del crate de voz y dime cuáles fallan";
    let ok = |out: &str| accept(said, out, Tier::Short, Lang::Es);
    assert_eq!(
        ok("Corre los tests del crate de voz y dime cuáles fallan.").as_deref(),
        Ok("Corre los tests del crate de voz y dime cuáles fallan.")
    );
    assert_eq!(
        ok(" **Corre** los tests del crate de voz y dime cuáles fallan. ").as_deref(),
        Ok("Corre los tests del crate de voz y dime cuáles fallan.")
    );
    assert_eq!(ok(""), Err("empty"));
    assert_eq!(ok("<dictado>corre los tests</dictado>"), Err("echo"));
    assert_eq!(ok("```\ncargo test -p tiro-engine\n```"), Err("code"));
    assert_eq!(
        ok(&"Corre los tests del crate de voz. ".repeat(4)),
        Err("long")
    );
    assert_eq!(ok("Corre tests."), Err("short"));
    assert_eq!(
        ok("Claro, aquí tienes la lista completa de pruebas fallidas."),
        Err("support")
    );
    assert_eq!(
        accept(
            "run cargo build release and check the binary size",
            "Ejecuta cargo build release y revisa el binary size.",
            Tier::Short,
            Lang::En
        ),
        Err("language")
    );
    assert_eq!(
        ok("Corre los 250 tests del crate de voz y dime cuáles fallan."),
        Err("number")
    );
    assert_eq!(
        accept(
            "revisa ⟦1⟧ y dime qué falla en el test",
            "Revisa y dime qué falla en el test.",
            Tier::Short,
            Lang::Es
        ),
        Err("markers")
    );
}

#[test]
fn a_number_said_in_words_may_come_back_in_digits() {
    assert!(new_numbers(
        "sube el timeout a cuarenta y cinco segundos",
        "Sube el timeout a 45 segundos."
    )
    .is_empty());
    assert_eq!(
        new_numbers(
            "sube el timeout del servidor",
            "Sube el timeout del servidor a 450."
        ),
        ["450"]
    );
    // One or two digits are not told from a list marker.
    assert!(new_numbers(
        "haz las tareas del servidor",
        "1. Haz las tareas del servidor."
    )
    .is_empty());
    assert!(new_numbers("la versión 2.3.1", "La versión 2.3.1.").is_empty());
}

#[test]
fn a_constraint_that_did_not_reach_the_answer_is_found() {
    let said = "Quiero que el login bloquee al tercer intento, y no uses sleep en ningún lado. El reloj llega por parámetro.";
    assert_eq!(
        lost_constraints(
            said,
            "Quiero que el login bloquee al tercer intento. El reloj llega por parámetro."
        ),
        ["y no uses sleep en ningún lado."]
    );
    assert!(lost_constraints(
        said,
        "Quiero que el login bloquee al tercer intento, sin sleep. El reloj llega por parámetro."
    )
    .is_empty());
    // What the person took back may vanish.
    let said = "Agrega un caché en memoria, no, mejor no, olvida el caché. Solo quita la consulta duplicada.";
    assert!(lost_constraints(said, "Solo quita la consulta duplicada.").is_empty());
}

#[test]
fn a_substitution_that_does_not_sound_like_what_was_said_is_undone() {
    let said = "por qué el layout de una ventana pisa al de la otra";
    let (text, undone) = veto(
        said,
        "¿Por qué el layout de una ventana es igual al de la otra?",
        &[],
    );
    assert_eq!(
        text,
        "¿Por qué el layout de una ventana pisa al de la otra?"
    );
    assert_eq!(undone, [("pisa".to_string(), "es igual".to_string())]);
    // A word heard wrong and put right sounds like it; a candidate is trusted.
    let fixed = "Revisa la cláusula de la fianza.";
    assert_eq!(
        veto("revisa la cláusula de la finanza", fixed, &[]).0,
        fixed
    );
    let terms = vec!["kubectl".to_string()];
    assert_eq!(
        veto(
            "el deploy va con cube cuddle apply",
            "El deploy va con kubectl apply.",
            &terms
        )
        .0,
        "El deploy va con kubectl apply."
    );
    // A correction keeps what came after it, which the person did say.
    let fixed = "Cambia el fondo a negro.";
    assert_eq!(
        veto("cambia el fondo a gris no mejor a negro", fixed, &[]).0,
        fixed
    );
}

#[test]
fn a_long_text_is_improved_in_pieces_cut_at_sentence_ends() {
    let sentence = "Esta es una frase de ocho palabras exactas. ";
    assert_eq!(pieces(&sentence.repeat(30)).len(), 1); // 240 words
    let parts = pieces(sentence.repeat(100).trim()); // 800 words
    assert_eq!(parts.len(), 4);
    assert!(parts
        .iter()
        .all(|p| p.ends_with('.') && p.split_whitespace().count() <= 220));
    assert_eq!(parts.join(" "), sentence.repeat(100).trim());
    // A typed list keeps its lines inside each piece, the short last one joined included.
    let list = "- revisa el archivo de configuración del servicio\n".repeat(60); // 480 words
    let parts = pieces(list.trim());
    assert_eq!(parts.len(), 2);
    assert_eq!(parts.join("\n"), list.trim());
    assert!(parts.iter().all(|p| p
        .lines()
        .all(|l| l.starts_with("- revisa") && l.ends_with("servicio"))));
    // Speech with no stop in it is cut by words.
    let parts = pieces("palabra ".repeat(700).trim());
    assert_eq!(
        parts
            .iter()
            .map(|p| p.split_whitespace().count())
            .collect::<Vec<_>>(),
        [220, 220, 260]
    );
}

#[test]
fn a_text_too_short_to_ask_stands_and_the_model_is_not_asked() {
    let mut ask = |_: &Ask| -> Result<String, ()> { panic!("asked") };
    let done = improve("sí, hazlo", &[], &[], false, true, &mut ask).unwrap();
    assert_eq!((done.text.as_str(), done.asked), ("sí, hazlo", 0));
}

#[test]
fn a_refused_piece_stands_and_a_failure_to_ask_is_an_error() {
    let said = "eh corre los tests del crate de voz y dime cuáles fallan";
    let mut answer = |_: &Ask| -> Result<String, ()> {
        Ok("Claro, aquí tienes todo lo que pediste al respecto.".into())
    };
    let done = improve(said, &[], &[], false, true, &mut answer).unwrap();
    assert_eq!(
        (done.text.as_str(), done.refused.as_slice()),
        (said, &["support"][..])
    );
    let mut fail = |_: &Ask| -> Result<String, &str> { Err("down") };
    assert_eq!(
        improve(said, &[], &[], false, true, &mut fail).unwrap_err(),
        "down"
    );
}
