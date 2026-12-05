//! The language of the interface: Spanish, in which the app is written, or English, looked
//! up here by the Spanish text. What Tiro hears is another matter: the models recognise the
//! languages of [`SPOKEN`], whichever of the two the interface is in.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    /// The system's language when it is Spanish; English for every other.
    pub fn system() -> Lang {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: no arguments, no state; the low ten bits are the primary language.
            if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x0a { Lang::Es } else { Lang::En }
        }
        #[cfg(not(windows))]
        {
            let spanish = ["LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
                .is_some_and(|v| v.starts_with("es"));
            if spanish { Lang::Es } else { Lang::En }
        }
    }

    /// Its own name, as its speakers write it.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Sets the language every text is made in from now on. The windows are built again by
/// whoever calls this (`lib.rs`): a text already on screen keeps the language it was made in.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::En as u8 { Lang::En } else { Lang::Es }
}

/// `es` in the interface's language.
pub fn tr(es: &'static str) -> &'static str {
    tr_in(current(), es)
}

/// `es`, a text with a `{}` for each of `args`, in the interface's language.
pub fn trf(es: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    use std::fmt::Write;
    let (mut out, mut rest, mut args) = (String::new(), tr(es), args.iter());
    while let Some((before, after)) = rest.split_once("{}") {
        out.push_str(before);
        if let Some(arg) = args.next() {
            let _ = write!(out, "{arg}");
        }
        rest = after;
    }
    out + rest
}

/// A number written for Spanish (`6,4`), as the interface's language writes it.
pub fn number(es: String) -> String {
    if current() == Lang::En { es.replace(',', ".") } else { es }
}

/// The languages the models recognise, as (ISO 639-1, name in Spanish, name in English), by
/// name in Spanish. The first [`FINAL`] are those Parakeet Ultra writes the final text of
/// (`tiro_engine::pipeline::PARAKEET_LANGUAGES`); the rest are heard and written by Nemotron
/// 3.5 alone, as its file declares (`general.languages`).
pub const SPOKEN: [(&str, &str, &str); 33] = [
    ("de", "Alemán", "German"),
    ("bg", "Búlgaro", "Bulgarian"),
    ("cs", "Checo", "Czech"),
    ("hr", "Croata", "Croatian"),
    ("da", "Danés", "Danish"),
    ("sk", "Eslovaco", "Slovak"),
    ("sl", "Esloveno", "Slovenian"),
    ("es", "Español", "Spanish"),
    ("et", "Estonio", "Estonian"),
    ("fi", "Finés", "Finnish"),
    ("fr", "Francés", "French"),
    ("el", "Griego", "Greek"),
    ("hu", "Húngaro", "Hungarian"),
    ("en", "Inglés", "English"),
    ("it", "Italiano", "Italian"),
    ("lv", "Letón", "Latvian"),
    ("lt", "Lituano", "Lithuanian"),
    ("mt", "Maltés", "Maltese"),
    ("nl", "Neerlandés", "Dutch"),
    ("pl", "Polaco", "Polish"),
    ("pt", "Portugués", "Portuguese"),
    ("ro", "Rumano", "Romanian"),
    ("ru", "Ruso", "Russian"),
    ("sv", "Sueco", "Swedish"),
    ("uk", "Ucraniano", "Ukrainian"),
    ("ar", "Árabe", "Arabic"),
    ("zh", "Chino", "Chinese"),
    ("ko", "Coreano", "Korean"),
    ("hi", "Hindi", "Hindi"),
    ("ja", "Japonés", "Japanese"),
    ("nb", "Noruego", "Norwegian"),
    ("tr", "Turco", "Turkish"),
    ("vi", "Vietnamita", "Vietnamese"),
];

/// How many of [`SPOKEN`] Parakeet Ultra writes the final text of.
pub const FINAL: usize = 25;

/// The names of `languages` in the interface's language, in its alphabetical order, as one
/// line.
pub fn names(languages: &[(&str, &'static str, &'static str)]) -> String {
    let english = current() == Lang::En;
    let mut names: Vec<&str> = languages.iter().map(|(_, es, en)| if english { *en } else { *es }).collect();
    if english {
        names.sort_unstable();
    }
    names.join(" · ")
}

/// `es` in `lang`: itself in Spanish, and in English too when it has no translation.
pub fn tr_in(lang: Lang, es: &'static str) -> &'static str {
    if lang == Lang::Es {
        return es;
    }
    match es {
        // The first run.
        "Idioma" => "Language",
        "Bienvenida" => "Welcome",
        "Micrófono" => "Microphone",
        "Atajo" => "Shortcut",
        "Texto" => "Text",
        "Modelos" => "Models",
        "Descarga" => "Download",
        "Listo" => "Ready",
        "Todo se procesa en este equipo. Ni el audio ni el texto salen de él." => {
            "Everything is processed on this computer. Neither the audio nor the text leaves it."
        }
        "PASO {} DE {}" => "STEP {} OF {}",
        "Atrás" => "Back",
        "Continuar" => "Continue",
        "El idioma de la interfaz" => "The interface language",
        "Solo la interfaz está en estos dos idiomas. Al dictar, Tiro reconoce {}: los que conocen sus modelos, sin elegir ninguno antes de hablar." => {
            "Only the interface comes in these two languages. When you dictate, Tiro recognises {}: the ones its models know, with none to pick before you speak."
        }
        "Ver los idiomas que reconoce" => "See the languages it recognises",
        "Ocultar los idiomas" => "Hide the languages",
        "PARAKEET ULTRA ESCRIBE EL TEXTO DEFINITIVO · {}" => "PARAKEET ULTRA WRITES THE FINAL TEXT · {}",
        "NEMOTRON 3.5 LOS OYE Y ESCRIBE SOLO · {}" => "NEMOTRON 3.5 HEARS AND WRITES THEM ALONE · {}",
        "Es lo que declaran los modelos. Tiro se midió en español e inglés; en los demás, la calidad puede variar." => {
            "This is what the models declare. Tiro was measured in Spanish and English; in the others, quality may vary."
        }
        "Escribe con la voz, en cualquier aplicación" => "Write with your voice, in any app",
        "Pulsas un atajo, hablas, y Tiro pega el texto donde estabas escribiendo. Vamos a dejarlo a tu gusto en unos pocos pasos." => {
            "You press a shortcut, speak, and Tiro pastes the text where you were typing. A few steps set it up the way you like."
        }
        "Dicta donde escribes" => "Dictate where you type",
        "Correo, documentos, chats o el terminal: el texto llega a la ventana que tenías delante." => {
            "Email, documents, chats or the terminal: the text lands in the window you had in front."
        }
        "Español, inglés y {} más" => "English, Spanish and {} more",
        "Reconoce el idioma solo. No hay que elegirlo antes de hablar." => {
            "It recognises the language by itself. You never pick it before speaking."
        }
        "Nada sale de tu equipo" => "Nothing leaves your computer",
        "Los modelos se descargan una vez y corren aquí, sin cuenta y sin conexión." => {
            "The models are downloaded once and run here, with no account and no connection."
        }
        "Usar los ajustes recomendados y descargar" => "Use the recommended settings and download",
        "Empezar" => "Start",
        "¿Con qué micrófono?" => "Which microphone?",
        "Di algo: si las barras se mueven, Tiro te oye." => "Say something: if the bars move, Tiro hears you.",
        "Predeterminado del sistema" => "System default",
        "No pude abrir ese micrófono" => "That microphone could not be opened",
        "Te oigo bien" => "I hear you well",
        "Di algo…" => "Say something…",
        "Elige otro, o revisa que Windows deje a las aplicaciones usar el micrófono." => {
            "Choose another, or check that Windows lets apps use the microphone."
        }
        "Así se ve el indicador flotante mientras dictas." => "This is how the floating indicator looks while you dictate.",
        "Silenciar los altavoces mientras dicto" => "Mute the speakers while I dictate",
        "Un sonido corto al empezar y al terminar" => "A short sound at the start and at the end",
        "El atajo para dictar" => "The shortcut to dictate",
        "Funciona desde cualquier ventana. Púlsalo una vez para empezar y otra para terminar." => {
            "It works from any window. Press it once to start and again to finish."
        }
        "Cambiar" => "Change",
        "Ese atajo ya lo usa otra aplicación: cámbialo." => "Another app already uses that shortcut: change it.",
        "Mantenerlo pulsado también dicta" => "Holding it down dictates too",
        "Hablas mientras lo sostienes y sueltas para terminar." => "You speak while you hold it and release to finish.",
        "Terminar solo tras un silencio" => "Finish by itself after a silence",
        "Tras {} segundos sin hablar" => "After {} seconds without speech",
        "Nunca: termino yo con el atajo" => "Never: I finish with the shortcut",
        "termina el dictado; con el texto en revisión, lo descarta." => {
            "finishes the dictation; with the text under review, discards it."
        }
        "eh bueno" => "uh well",
        "quiero que revises" => "I want you to check",
        "el contrato no espera" => "the contract no wait",
        "el anexo y me digas tres cosas el plazo el precio y la fianza" => {
            "the annex and tell me three things the term the price and the deposit"
        }
        "¿Qué hace Tiro con lo que dices?" => "What does Tiro do with what you say?",
        "Tal cual" => "As heard",
        "Lo que se oyó, con su puntuación." => "What was heard, with its punctuation.",
        "Limpio" => "Clean",
        "Sin muletillas ni rectificaciones." => "No fillers, no self-corrections.",
        "Con formato" => "Formatted",
        "Limpio, con listas y párrafos." => "Clean, with lists and paragraphs.",
        "TÚ DICES" => "YOU SAY",
        "Tiro solo añade la puntuación." => "Tiro only adds the punctuation.",
        "Tachado: lo que Tiro quita." => "Struck through: what Tiro takes out.",
        "TIRO ESCRIBE" => "TIRO WRITES",
        "Eh, bueno, quiero que revises el contrato, no, espera, el anexo, y me digas tres cosas: el plazo, el precio y la fianza." => {
            "Uh, well, I want you to check the contract, no, wait, the annex, and tell me three things: the term, the price and the deposit."
        }
        "Quiero que revises el anexo y me digas tres cosas: el plazo, el precio y la fianza." => {
            "I want you to check the annex and tell me three things: the term, the price and the deposit."
        }
        "Quiero que revises el anexo y me digas tres cosas:" => "I want you to check the annex and tell me three things:",
        "1. El plazo." => "1. The term.",
        "2. El precio." => "2. The price.",
        "3. La fianza." => "3. The deposit.",
        "«Tal cual» no descarga el modelo de pulido: {} menos. Se puede cambiar después, también por aplicación." => {
            "“As heard” does not download the polish model: {} less. It can be changed later, per app too."
        }
        "Enseñarme el texto antes de insertarlo" => "Show me the text before inserting it",
        "Ctrl+Enter lo inserta, Esc lo descarta. Sin esto, se pega al terminar." => {
            "Ctrl+Enter inserts it, Esc discards it. Without this, it is pasted when you finish."
        }
        "GPU dedicada detectada · {}{}" => "Dedicated GPU detected · {}{}",
        "GPU dedicada con poca memoria · {}{}" => "Dedicated GPU with little memory · {}{}",
        "Sin GPU dedicada · {} núcleos" => "No dedicated GPU · {} cores",
        "voz {} · pulido {}" => "speech {} · polish {}",
        "Tu equipo puede con más" => "Your computer can do more",
        "Los modelos para tu equipo" => "The models for your computer",
        "Rápido" => "Fast",
        "Recomendado" => "Recommended",
        "El de todos los equipos. Texto pulido casi al instante en tu GPU." => {
            "The one for every computer. Polished text almost at once on your GPU."
        }
        "VOZ" => "SPEECH",
        "PULIDO" => "POLISH",
        "TARDA" => "TAKES",
        "DISCO" => "DISK",
        "Parakeet Ultra: 4,6 % de palabras erradas en español, 1,4 % en inglés." => {
            "Parakeet Ultra: 4.6% of words wrong in Spanish, 1.4% in English."
        }
        "Gemma 4 E4B: acierta 175 de 186 textos de prueba." => "Gemma 4 E4B: gets 175 of 186 test texts right.",
        "0,4 s en pulir un párrafo." => "0.4 s to polish a paragraph.",
        "El tuyo" => "Yours",
        "Hechos para el procesador: Tiro transcribe mientras hablas y, al terminar, solo falta el último tramo." => {
            "Made for the processor: Tiro transcribes while you speak and, when you finish, only the last stretch is left."
        }
        "Parakeet Ultra: texto 0,6 s después de terminar." => "Parakeet Ultra: text 0.6 s after you finish.",
        "Gemma 4 E4B: 1,7 s para un dictado de 11 s." => "Gemma 4 E4B: 1.7 s for an 11 s dictation.",
        "Guarda además unos 100 MB por tipo de texto para arrancar al instante." => {
            "It also keeps about 100 MB per kind of text, to start at once."
        }
        "Máxima calidad" => "Best quality",
        "Usa la GPU" => "Uses the GPU",
        "Oye y pule mejor, sobre todo rectificaciones y textos largos." => {
            "It hears and polishes better, above all self-corrections and long texts."
        }
        "Cohere Transcribe: 3,6 % en español, 0,4 % en inglés." => "Cohere Transcribe: 3.6% in Spanish, 0.4% in English.",
        "Gemma 4 12B: acierta 180 de 186." => "Gemma 4 12B: gets 180 of 186 right.",
        "1,0 s en pulir un párrafo." => "1.0 s to polish a paragraph.",
        "rápidos {} · calidad {}" => "fast {} · quality {}",
        "Necesita 12 GB" => "Needs 12 GB",
        "Necesita GPU" => "Needs a GPU",
        "Modelos más grandes, que piden una tarjeta gráfica con 12 GB de memoria de vídeo o más. En la de este equipo no caben." => {
            "Larger models, which ask for a graphics card with 12 GB of video memory or more. They do not fit in this computer's."
        }
        "Modelos más grandes, que solo van fluidos en una tarjeta gráfica dedicada. En este equipo tardarían varias veces más que los rápidos." => {
            "Larger models, which only run smoothly on a dedicated graphics card. On this computer they would take several times longer than the fast ones."
        }
        "Si más adelante cambias de tarjeta, Tiro te lo ofrecerá en Modelos." => {
            "If you change the card later, Tiro will offer it in Models."
        }
        "Medido en una Radeon RX 7900 XTX con 186 textos de prueba y 24 grabaciones. Los rápidos se quedan de reserva: Tiro los usa si la GPU no está disponible." => {
            "Measured on a Radeon RX 7900 XTX with 186 test texts and 24 recordings. The fast ones stay as a reserve: Tiro uses them if the GPU is not available."
        }
        "Tiempos medidos en cuatro núcleos de portátil, sin GPU. Los de tu equipo dependen de su procesador." => {
            "Times measured on four laptop cores, with no GPU. Yours depend on your processor."
        }
        " · {} libres" => " · {} free",
        "No hay sitio: faltan {} en el disco{}" => "No room: {} needed on the disk{}",
        "Ya descargado: {}" => "Already downloaded: {}",
        "Descarga: {}{}" => "Download: {}{}",
        "Descargar" => "Download",
        "En el equipo · {}" => "On this computer · {}",
        "Preparando…" => "Preparing…",
        "En pausa · " => "Paused · ",
        "{}{} de {}" => "{}{} of {}",
        "{} de {}" => "{} of {}",
        "En pausa · {}" => "Paused · {}",
        "En cola · {}" => "Queued · {}",
        "Pendiente · {}" => "Pending · {}",
        "Modelos descargados" => "Models downloaded",
        "Descargando los modelos" => "Downloading the models",
        "Tiro ya no necesita la red. Lo que elegiste está en este equipo y comprobado." => {
            "Tiro no longer needs the network. What you chose is on this computer and checked."
        }
        "Es la única vez que Tiro usa la red. Podrás continuar cuando termine: el último paso prueba los modelos que elegiste." => {
            "This is the only time Tiro uses the network. You can go on when it ends: the last step tries the models you chose."
        }
        "Voz" => "Speech",
        "Pulido" => "Polish",
        "Nemotron 3.5 y Parakeet Ultra" => "Nemotron 3.5 and Parakeet Ultra",
        "Cohere Transcribe y Gemma 4 12B" => "Cohere Transcribe and Gemma 4 12B",
        "Cada archivo coincide con su huella publicada." => "Every file matches its published hash.",
        "Si se corta, sigue donde se quedó." => "If it is cut off, it goes on from where it was.",
        "Pausar" => "Pause",
        "Reintentar" => "Retry",
        "Reanudar" => "Resume",
        "Espera mientras se descargan los modelos" => "Wait while the models download",
        "Pruébalo aquí" => "Try it here",
        "Pulsa" => "Press",
        "y di una frase. Vuelve a pulsarlo para terminar." => "and say a sentence. Press it again to finish.",
        "Tu primer dictado" => "Your first dictation",
        "Lo que digas aparece aquí, igual que aparecerá en cualquier otra aplicación." => {
            "What you say appears here, just as it will in any other app."
        }
        "ESCUCHANDO: PULSA EL ATAJO PARA TERMINAR" => "LISTENING: PRESS THE SHORTCUT TO FINISH",
        "ESCRIBIENDO…" => "WRITING…",
        "Abrir Tiro al iniciar sesión" => "Open Tiro when I sign in",
        "Se queda en la bandeja, sin modelos cargados hasta que dictes." => {
            "It stays in the tray, with no models loaded until you dictate."
        }
        "Aspecto" => "Appearance",
        "Sistema" => "System",
        "Claro" => "Light",
        "Oscuro" => "Dark",
        "Lo demás (vocabulario, atajos, reglas por aplicación) está en la ventana de Tiro." => {
            "The rest (vocabulary, shortcuts, rules per app) is in Tiro's window."
        }
        "Terminar" => "Finish",
        "queda menos de 1 min" => "less than 1 min left",
        "queda 1 min" => "1 min left",
        "quedan {} min" => "{} min left",
        "quedan {} h {} min" => "{} h {} min left",
        "La descarga no terminó; vuelve a intentarlo." => "The download did not finish; try again.",
        "No se pudo iniciar la descarga (tiro-engine)." => "The download could not start (tiro-engine).",

        // The window.
        "Dictar" => "Dictate",
        "Habla y prueba cada función" => "Speak and try each feature",
        "Historial" => "History",
        "Lo que ya dictaste" => "What you have dictated",
        "Vocabulario" => "Vocabulary",
        "Nombres, siglas y textos guardados" => "Names, acronyms and saved texts",
        "Quién escucha y quién pule" => "Who listens and who polishes",
        "Ajustes" => "Settings",
        "Atajos, tema y por aplicación" => "Shortcuts, theme and per app",
        "ESTADO" => "STATUS",
        "Falta descargar la voz" => "The speech models are not downloaded",
        "Otra aplicación usa el atajo" => "Another app uses the shortcut",
        "Listo, todo local" => "Ready, all local",
        "Pulido: sin descargar" => "Polish: not downloaded",
        "Pule: Gemma 4 12B, en la GPU" => "Polishes: Gemma 4 12B, on the GPU",
        "Pule: Gemma 4 E4B" => "Polishes: Gemma 4 E4B",
        "Lo que puedes hacer con la voz" => "What you can do with your voice",
        "ESCUCHANDO" => "LISTENING",
        "PROCESANDO" => "PROCESSING",
        "MICRÓFONO LISTO" => "MICROPHONE READY",
        "Pulsa el atajo y habla. Tiro escribe donde esté el cursor." => {
            "Press the shortcut and speak. Tiro writes where the cursor is."
        }
        "una vez para empezar y otra para terminar, o mantenlo pulsado" => "once to start and again to finish, or hold it down",
        "una vez para empezar y otra para terminar" => "once to start and again to finish",
        "Probar aquí" => "Try here",
        "Cancelar" => "Cancel",
        "Probar aquí no inserta en ninguna parte: una tecla dicha aparece entre corchetes." => {
            "Trying here inserts nowhere: a spoken key appears in brackets."
        }
        "ACTIVA" => "ON",
        "APAGADA" => "OFF",
        "Dices: «eh entonces nos vemos el el martes a las diez»" => "You say: “uh so let's meet on on Tuesday at ten”",
        "Escribe: Entonces nos vemos el martes a las 10." => "It writes: So let's meet on Tuesday at 10.",
        "FALTA EL MODELO" => "MODEL MISSING",
        "Cambiar por voz" => "Change by voice",
        "Dices: «cambia martes por jueves y hazlo más formal»" => "You say: “change Tuesday to Thursday and make it more formal”",
        "Escribe: Nos reuniremos el jueves a las 10." => "It writes: We will meet on Thursday at 10.",
        "Teclas dichas" => "Spoken keys",
        "Dices: «ya subí los cambios, pulsa enter»" => "You say: “I pushed the changes, press enter”",
        "Escribe: Ya subí los cambios. Y lo envía." => "It writes: I pushed the changes. And sends it.",
        "«pulsa enter», «nuevo párrafo», «fin del dictado»" => "“press enter”, “new paragraph”, “stop dictation”",
        "Diccionario" => "Dictionary",
        "Oye: «el repo de enes hache»" => "It hears: “the en es aitch repo”",
        "Escribe: El repo de NSH." => "It writes: The NSH repo.",
        "Tus nombres y siglas" => "Your names and acronyms",
        "PALABRA" => "WORD",
        "PALABRAS" => "WORDS",
        "VACÍO" => "EMPTY",
        "Textos guardados" => "Saved texts",
        "Dices: «mi firma»" => "You say: “my signature”",
        "Escribe: el texto completo que guardaste con ese nombre." => "It writes: the whole text you saved under that name.",
        "Una frase escribe un bloque" => "A phrase writes a block",
        "TEXTO" => "TEXT",
        "TEXTOS" => "TEXTS",
        "NINGUNO" => "NONE",
        "Por aplicación" => "Per app",
        "Regla: «Code: sin pulir, enter»" => "Rule: “Code: raw, enter”",
        "En Code dicta tal cual y envía; en el resto, pule." => "In Code it dictates as heard and sends; elsewhere, it polishes.",
        "Cada programa, a su modo" => "Each program, its own way",
        "REGLA" => "RULE",
        "REGLAS" => "RULES",
        "SIN REGLAS" => "NO RULES",
        "ATAJOS" => "SHORTCUTS",
        "Pegar el último" => "Paste the last one",
        "Cambiar la selección" => "Change the selection",
        "AUDIO GUARDADO" => "AUDIO KEPT",
        "INSERTADO" => "INSERTED",
        "DESCARTADO" => "DISCARDED",
        "COPIADO" => "COPIED",
        "SIN USAR" => "NOT USED",
        "LOCALES, EN TU EQUIPO" => "LOCAL, ON YOUR COMPUTER",
        "GPU dedicada · {}" => "Dedicated GPU · {}",
        "Nivel de calidad" => "Quality level",
        "Parakeet Ultra y Gemma 4 E4B. En cualquier equipo." => "Parakeet Ultra and Gemma 4 E4B. On any computer.",
        "Cohere Transcribe y Gemma 4 12B, en la GPU." => "Cohere Transcribe and Gemma 4 12B, on the GPU.",
        "Cohere Transcribe y Gemma 4 12B, en la GPU. Descárgalo para elegirlo." => {
            "Cohere Transcribe and Gemma 4 12B, on the GPU. Download it to choose it."
        }
        "Si la GPU no está disponible, Tiro usa el nivel rápido sin preguntar." => {
            "If the GPU is not available, Tiro uses the fast level without asking."
        }
        "En este equipo" => "On this computer",
        "Nemotron 3.5 escucha mientras hablas; Parakeet Ultra escribe el texto definitivo." => {
            "Nemotron 3.5 listens while you speak; Parakeet Ultra writes the final text."
        }
        "Gemma 4 E4B quita muletillas y rectificaciones. Opcional." => "Gemma 4 E4B takes out fillers and self-corrections. Optional.",
        "Máxima calidad, para GPU" => "Best quality, for a GPU",
        "Máxima calidad, para un Mac con 24 GB" => "Best quality, for a Mac with 24 GB",
        "{} detectado · {} de memoria" => "{} detected · {} of memory",
        "{} · {} de memoria" => "{} · {} of memory",
        "Tu Mac puede con más" => "Your Mac can do more",
        "Los modelos para tu Mac" => "The models for your Mac",
        "El de todos los equipos. Texto pulido en un momento en tu chip." => {
            "The one for every computer. Polished text in a moment on your chip."
        }
        "Unos 1,5 s en pulir un párrafo (estimado)." => "About 1.5 s to polish a paragraph (estimated).",
        "Hechos para tu chip: Tiro transcribe mientras hablas y, al terminar, solo falta el último tramo." => {
            "Made for your chip: Tiro transcribes while you speak and, when you finish, only the last stretch is left."
        }
        "De 1,5 a 4 s en pulir un párrafo, según el chip (estimado)." => {
            "From 1.5 to 4 s to polish a paragraph, depending on the chip (estimated)."
        }
        "Usa tu chip M" => "Uses your M chip",
        "Unos 4 s en pulir un párrafo (estimado)." => "About 4 s to polish a paragraph (estimated).",
        "Necesita 24 GB" => "Needs 24 GB",
        "Modelos más grandes, que piden un Mac con 24 GB de memoria o más. En un Mac la memoria es una sola para el sistema, tus aplicaciones y los modelos, y en este no caben con holgura." => {
            "Larger models, which ask for a Mac with 24 GB of memory or more. On a Mac the memory is one for the system, your apps and the models, and on this one they do not fit with room to spare."
        }
        "Si más adelante cambias de Mac, Tiro te lo ofrecerá en Modelos." => {
            "If you change your Mac later, Tiro will offer it in Models."
        }
        "Precisión medida con 186 textos de prueba y 24 grabaciones. Tiempos estimados para un chip M Pro; en un Max, cerca de la mitad. Los rápidos se quedan de reserva: Tiro los usa si los grandes no cargan." => {
            "Accuracy measured with 186 test texts and 24 recordings. Times estimated for an M Pro chip; on a Max, about half. The fast ones stay as a reserve: Tiro uses them if the large ones do not load."
        }
        "Precisión medida con 186 textos de prueba y 24 grabaciones. Los tiempos son estimados: dependen del chip de tu Mac." => {
            "Accuracy measured with 186 test texts and 24 recordings. The times are estimates: they depend on your Mac's chip."
        }
        "Pule: Gemma 4 12B, en tu chip" => "Polishes: Gemma 4 12B, on your chip",
        "Cohere Transcribe y Gemma 4 12B, en tu chip." => "Cohere Transcribe and Gemma 4 12B, on your chip.",
        "Cohere Transcribe y Gemma 4 12B, en tu chip. Descárgalo para elegirlo." => {
            "Cohere Transcribe and Gemma 4 12B, on your chip. Download it to choose it."
        }
        "Si los modelos grandes no cargan, Tiro usa el nivel rápido sin preguntar." => {
            "If the large models do not load, Tiro uses the fast level without asking."
        }
        "Oye y pule mejor: 180 de 186 textos de prueba frente a 175; en español, 3,6 % de palabras erradas frente a 4,6 %. Pide antes la voz y el pulido, que quedan de reserva." => {
            "It hears and polishes better: 180 of 186 test texts against 175; in Spanish, 3.6% of words wrong against 4.6%. It asks for speech and polish first, which stay as a reserve."
        }
        "CARPETA: {}" => "FOLDER: {}",
        "Descargar · {}" => "Download · {}",
        "PREPARANDO…" => "PREPARING…",
        "{} DE {}" => "{} OF {}",
        "TUS PALABRAS" => "YOUR WORDS",
        "Sugerencias" => "Suggestions",
        "Palabras que corregiste al revisar un dictado. Añádelas y Tiro las escribirá bien la próxima vez." => {
            "Words you put right while reviewing a dictation. Add them and Tiro will write them well next time."
        }
        "Añadir" => "Add",
        "Descartar" => "Discard",
        "Nombres y palabras que Tiro debe escribir a tu manera. Dile cómo podría oírlas y las corregirá siempre, con o sin pulido; sin eso, son pistas para el pulido." => {
            "Names and words Tiro should write your way. Tell it how it might hear them and it will always put them right, with or without the polish; without that, they are hints for the polish."
        }
        "Buscar palabras" => "Search words",
        "Añadir palabra" => "Add word",
        "SE ESCRIBE" => "WRITTEN AS",
        "TIRO PODRÍA OÍR · SEPARA CON COMAS" => "TIRO MIGHT HEAR · SEPARATE WITH COMMAS",
        "cuber netis, cube netes" => "cooper netties, cube nettis",
        "Guardar" => "Save",
        "TIRO PODRÍA OÍR" => "TIRO MIGHT HEAR",
        "QUÉ HACE" => "WHAT IT DOES",
        "Nada aún" => "Nothing yet",
        "Se corrige siempre" => "Always put right",
        "Pista de ortografía" => "Spelling hint",
        "Editar" => "Edit",
        "Aún no hay palabras. Añade la primera." => "No words yet. Add the first one.",
        "Ninguna palabra coincide." => "No word matches.",
        "PRUÉBALO · ESCRIBE LO QUE TIRO OIRÍA" => "TRY IT · TYPE WHAT TIRO WOULD HEAR",
        "le pedí a clawed que lo revise" => "I asked clawed to review it",
        "Di solo su frase y Tiro escribe el texto entero donde está el cursor." => {
            "Say only its phrase and Tiro writes the whole text where the cursor is."
        }
        "Buscar" => "Search",
        "Nuevo" => "New",
        "Sin frase" => "No phrase",
        "Aún no hay textos guardados." => "No saved texts yet.",
        "Ninguno coincide." => "None matches.",
        "CUANDO DICES SOLO" => "WHEN YOU SAY ONLY",
        "mi correo" => "my email",
        "ana@ejemplo.com" => "ana@example.com",
        "Se escribe tal cual: con sus saltos de línea, símbolos y enlaces." => {
            "It is written as it is here: line breaks, symbols and links included."
        }
        "ASÍ QUEDA" => "HOW IT COMES OUT",
        "Pulsa Nuevo para guardar un texto y dictarlo con una frase." => {
            "Press New to save a text and dictate it with a phrase."
        }
        "Al final de un dictado: «pulsa enter» lo envía y «fin del dictado» lo termina. En medio: «punto y aparte» o «nuevo párrafo» abre un párrafo y «salto de línea» una línea." => {
            "At the end of a dictation: “press enter” sends it and “stop dictation” finishes it. In the middle: “new paragraph” opens a paragraph and “new line” a line."
        }
        "Como dictado entero: «pulsa enter», «pulsa tab», «pulsa escape», «pulsa borrar», «deshaz eso», «rehaz eso», «selecciona todo». Se apagan en Ajustes." => {
            "As a whole dictation: “press enter”, “press tab”, “press escape”, “press backspace”, “undo that”, “redo that”, “select all”. They are turned off in Settings."
        }
        "Con el texto en revisión, el atajo dicta un cambio: «cambia martes por jueves», «en mayúsculas», o lo que quieras («hazlo más corto») si tienes el modelo de pulido." => {
            "With the text under review, the shortcut dictates a change: “change Tuesday to Thursday”, “uppercase”, or whatever you like (“make it shorter”) if you have the polish model."
        }
        "Ctrl+Alt+Espacio" => "Ctrl+Alt+Space",
        "Ctrl+Shift+Espacio" => "Ctrl+Shift+Space",
        "PREFERENCIAS" => "PREFERENCES",
        "Dictado" => "Dictation",
        "Pulsa una vez para empezar y otra para terminar, o mantenlo pulsado mientras hablas." => {
            "Press once to start and again to finish, or hold it down while you speak."
        }
        "Ese atajo ya lo usa otra aplicación; elige otro." => "Another app already uses that shortcut; choose another.",
        "Sin pulir: tal cual. Limpio: sin muletillas ni errores. Con formato: además listas y párrafos." => {
            "Unpolished: as heard. Clean: no fillers or mistakes. Formatted: lists and paragraphs too."
        }
        "Sin pulir" => "Unpolished",
        "Confirmar antes de insertar" => "Confirm before inserting",
        "Muestra el texto para revisarlo antes de insertarlo. Desactivado: se inserta al terminar." => {
            "Shows the text for a review before inserting it. Off: it is inserted when you finish."
        }
        "Mantener para hablar" => "Hold to talk",
        "Mantén el atajo pulsado y suéltalo al terminar. Un toque corto sigue empezando y terminando." => {
            "Hold the shortcut down and release it when you finish. A short press still starts and finishes."
        }
        "Terminar al callar" => "Finish on silence",
        "El dictado termina solo tras ese silencio, sin pulsar nada." => {
            "The dictation finishes by itself after that silence, with nothing to press."
        }
        "Atajo sin pulido" => "Unpolished shortcut",
        "El mismo atajo con Shift dicta tal cual, para un nombre, una ruta o un comando." => {
            "The same shortcut with Shift dictates as heard, for a name, a path or a command."
        }
        "Pegar el último dictado" => "Paste the last dictation",
        "Lo pega otra vez donde estés: por si fue a otro sitio o a ninguno." => {
            "Pastes it again where you are: in case it went somewhere else or nowhere."
        }
        "Cambiar la selección por voz" => "Change the selection by voice",
        "Selecciona texto en cualquier aplicación, pulsa el atajo y di el cambio." => {
            "Select text in any app, press the shortcut and say the change."
        }
        "Silenciar los altavoces al dictar" => "Mute the speakers while dictating",
        "Lo que suena no llega al micrófono; vuelven al terminar." => {
            "What is playing does not reach the microphone; they come back when you finish."
        }
        "Sonidos" => "Sounds",
        "Texto en vivo" => "Live text",
        "Lo que se va oyendo, hasta tres líneas sobre el widget mientras dictas. No se escribe nada hasta que terminas." => {
            "What is heard so far, up to three lines over the widget while you dictate. Nothing is written until you finish."
        }
        "Ver el texto mientras hablas" => "See the text as you speak",
        "Por si prefieres leer lo que entiende Tiro en lugar de fiarte solo del widget. Se puede cambiar en Ajustes." => {
            "In case you would rather read what Tiro understands than rely on the widget alone. It can be changed in Settings."
        }
        "Hola Marta, te escribo para" => "Hi Marta, I am writing to",
        " confirmar que" => " confirm that",
        "Un tono corto al empezar y al terminar." => "A short tone at the start and at the end.",
        "Inserción" => "Insertion",
        "«Pulsa enter», «punto y aparte», «deshaz eso»: la lista está en Vocabulario." => {
            "“Press enter”, “new paragraph”, “undo that”: the list is in Vocabulary."
        }
        "Enviar al insertar" => "Send on insert",
        "Pulsa Enter después de cada inserción: para chats y asistentes." => {
            "Presses Enter after every insertion: for chats and assistants."
        }
        "Teclas para pegar" => "Keys that paste",
        "Ctrl+V sirve en casi todo. En las terminales que Tiro conoce elige él las teclas." => {
            "Ctrl+V works almost everywhere. In the terminals Tiro knows it chooses the keys itself."
        }
        "Iniciar Tiro como administrador" => "Start Tiro as administrator",
        "No hace falta. Windows no deja que un programa normal escriba en una ventana abierta como administrador: ahí Tiro deja el texto copiado y lo pegas tú. Actívalo solo si dictas a menudo en ventanas así; Windows pedirá permiso una vez. Tiro, sus modelos y tu programa propio tendrán entonces todos los permisos, y otro programa de tu cuenta podría usar a Tiro para conseguirlos." => {
            "Not needed. Windows does not let a normal program write into a window opened as administrator: there Tiro leaves the text copied and you paste it. Turn it on only if you often dictate into such windows; Windows will ask for permission once. Tiro, its models and your own program will then have every permission, and another program of your account could use Tiro to get them."
        }
        "Windows no dio el permiso: Tiro sigue como estaba." => "Windows did not give the permission: Tiro stays as it was.",
        "Listo: vale desde la próxima vez que abras Tiro." => "Done: it applies the next time you open Tiro.",
        "Copiado: esa ventana se abrió como administrador y Tiro no puede escribir en ella. Pégalo tú." => {
            "Copied: that window was opened as administrator and Tiro cannot write into it. Paste it yourself."
        }
        "En una terminal no se puede cambiar la selección por voz." => "The selection cannot be changed by voice in a terminal.",
        "Esa orden no se usa en una terminal." => "That order is not used in a terminal.",
        "Una línea por programa, con lo que cambia en él: «Code: sin pulir, enter». Vale: sin pulir, limpio, con formato, enter, sin enter, revisar, sin revisar, terminal, sin terminal, ctrl+v, ctrl+shift+v, shift+insert. El nombre es el del programa (Code, chrome, WindowsTerminal). «terminal» es para un programa con una terminal dentro: el texto largo entra en trozos, para que Claude Code o Codex lo muestren entero." => {
            "One line per program, with what changes in it: “Code: raw, enter”. It takes: raw, clean, formatted, enter, no enter, review, no review, terminal, no terminal, ctrl+v, ctrl+shift+v, shift+insert. The name is the program's (Code, chrome, WindowsTerminal). “terminal” is for a program with a terminal inside: a long text goes in pieces, so Claude Code or Codex show it whole."
        }
        "Code: sin pulir, enter\nCursor: terminal\nslack: limpio, enter" => {
            "Code: raw, enter\nCursor: terminal\nslack: clean, enter"
        }
        "Programa propio" => "Your own program",
        "La ruta de un programa tuyo: recibe cada texto por su entrada y Tiro usa lo que escriba en su salida." => {
            "The path of a program of yours: it gets each text on its input and Tiro uses what it writes on its output."
        }
        "C:\\ruta\\programa.exe" => "C:\\path\\program.exe",
        "Iniciar con el sistema" => "Start with the system",
        "Recomendado: Tiro queda listo en la bandeja para el atajo." => "Recommended: Tiro stays ready in the tray for the shortcut.",
        "Configuración inicial" => "First setup",
        "Los pasos del primer día: idioma, micrófono, atajo, texto y modelos." => {
            "The steps of the first day: language, microphone, shortcut, text and models."
        }
        "Repetir" => "Repeat",
        "Idioma de la interfaz" => "Interface language",
        "Solo cambia la interfaz: al dictar, Tiro reconoce los idiomas de sus modelos." => {
            "It only changes the interface: when you dictate, Tiro recognises the languages of its models."
        }
        "Tema" => "Theme",
        "Claro u oscuro. El indicador flotante lleva el contrario, para verse sobre cualquier fondo." => {
            "Light or dark. The floating indicator wears the other one, to show on any background."
        }
        "Conservar el historial" => "Keep the history",
        "Los dictados más antiguos se borran solos." => "Older dictations are deleted by themselves.",
        "Siempre" => "Always",
        "30 días" => "30 days",
        "7 días" => "7 days",
        "TODOS TUS DICTADOS" => "ALL YOUR DICTATIONS",
        "Buscar en el historial" => "Search the history",
        "Se guardan todos los dictados, también los cancelados o descartados." => {
            "Every dictation is kept, the cancelled and discarded ones too."
        }
        "Transcribiendo…" => "Transcribing…",
        "Copiar sin pulir" => "Copy unpolished",
        "Copiar" => "Copy",
        "Borrar" => "Delete",

        // The floating indicator, the review and the tray.
        "Cargando modelos…" => "Loading models…",
        "Puliendo…" => "Polishing…",
        "SIN PULIR" => "UNPOLISHED",
        "LIMPIO" => "CLEAN",
        "CON FORMATO" => "FORMATTED",
        "Tu dictado" => "Your dictation",
        "Di el cambio: «hazlo más corto», «cambia martes por jueves»…" => {
            "Say the change: “make it shorter”, “change Tuesday to Thursday”…"
        }
        "Aplicando el cambio…" => "Applying the change…",
        "Se insertará en: {} · después, {}" => "It will be inserted in: {} · then, {}",
        "Se insertará en: {}" => "It will be inserted in: {}",
        "Sin destino: se copiará al portapapeles" => "No target: it will be copied to the clipboard",
        "Insertar" => "Insert",
        "Esc o × cierran · el dictado queda en el historial" => "Esc or × close · the dictation stays in the history",
        "Mientras corriges: Esc aplica el cambio" => "While you correct it: Esc applies the change",
        "Cerrar (Esc)" => "Close (Esc)",
        "Aplicando…" => "Applying…",
        "Esc o {} aplican el cambio" => "Esc or {} apply the change",
        "Espacio" => "Space",
        "Deshacer cambio" => "Undo change",
        "Rehacer cambio" => "Redo change",
        "Deshacer" => "Undo",
        "Rehacer" => "Redo",
        "Seleccionar todo" => "Select all",
        "Tiro: dictado local" => "Tiro: local dictation",
        "Abrir Tiro" => "Open Tiro",
        "Dictar / terminar" => "Dictate / finish",
        "Salir" => "Quit",

        // What a dictation says of itself.
        "Faltan los modelos de voz: descárgalos en Tiro." => "The speech models are missing: download them in Tiro.",
        "No se pudo iniciar el motor de voz (tiro-engine)." => "The speech engine could not start (tiro-engine).",
        "Ese cambio no se pudo aplicar." => "That change could not be applied.",
        "El motor de voz se detuvo." => "The speech engine stopped.",
        "No se oyó el cambio." => "The change was not heard.",
        "Ese cambio necesita el modelo de pulido (Modelos)." => "That change needs the polish model (Models).",
        "Selecciona primero el texto que quieres cambiar." => "Select first the text you want to change.",
        "Texto recuperado: está en el historial." => "Text recovered: it is in the history.",
        "No se pudo transcribir el audio guardado." => "The kept audio could not be transcribed.",
        "No se pudo pulsar la tecla: la aplicación ya no está al frente." => {
            "The key could not be pressed: the app is no longer in front."
        }
        "No se oyó nada." => "Nothing was heard.",
        "{} El audio está en el historial." => "{} The audio is in the history.",
        "Aún no hay dictados." => "There are no dictations yet.",
        "Pegado y copiado" => "Pasted and copied",
        "Copiado · pégalo" => "Copied · paste it",
        "Copiado. Para pegarlo solo, da a Tiro el permiso de Accesibilidad." => {
            "Copied. For Tiro to paste it by itself, give it the Accessibility permission."
        }
        "No se pudo copiar el texto." => "The text could not be copied.",
        "No hay micrófono." => "There is no microphone.",
        "El micrófono no envía sonido: ¿está silenciado o es otro?" => {
            "The microphone sends no sound: is it muted, or is it another one?"
        }
        "El sistema no deja usar el micrófono: revisa la privacidad del micrófono." => {
            "The system does not let Tiro use the microphone: check the microphone's privacy settings."
        }
        "Faltan los modelos: ábrelos en Tiro para descargarlos." => "The models are missing: open Tiro to download them.",
        "La grabación pasó de 10 minutos." => "The recording went over 10 minutes.",
        "Algo falló al dictar." => "Something failed while dictating.",
        // Updates of Tiro itself.
        "Reiniciar para actualizar a {}" => "Restart to update to {}",
        "No se pudo instalar Tiro {}. Descárgalo desde Ajustes." => {
            "Tiro {} could not be installed. Download it from Settings."
        }
        "NUEVA VERSIÓN" => "NEW VERSION",
        "Actualizaciones" => "Updates",
        "Buscar actualizaciones" => "Look for updates",
        "Tiro pregunta a GitHub cada hora si hay una versión nueva y la descarga. Nunca se reinicia solo." => {
            "Tiro asks GitHub every hour for a new version and downloads it. It never restarts by itself."
        }
        "Tienes Tiro {}." => "You have Tiro {}.",
        "Buscando una versión nueva…" => "Looking for a new version…",
        "Tienes Tiro {}, la última versión." => "You have Tiro {}, the latest version.",
        "Tiro {} ya salió. Este Tiro no se instala solo: descárgala de su página." => {
            "Tiro {} is out. This Tiro does not install itself: download it from its page."
        }
        "Descargando Tiro {}: {} %" => "Downloading Tiro {}: {}%",
        "Tiro {} está descargada. Se instala cuando reinicies." => {
            "Tiro {} is downloaded. It is installed when you restart."
        }
        "Tiro {} está descargada. Termina lo que tienes en marcha para reiniciar." => {
            "Tiro {} is downloaded. Finish what is under way to restart."
        }
        "No se pudo actualizar: {}" => "The update failed: {}",
        "Tiro {} está lista." => "Tiro {} is ready.",
        "Tiro {} ya salió." => "Tiro {} is out.",
        "Reiniciar y actualizar" => "Restart and update",
        "Ver la versión" => "See the version",
        "Buscando…" => "Looking…",
        "Descargando…" => "Downloading…",
        "Buscar ahora" => "Look now",
        // The installer and the uninstaller.
        "Elige el idioma" => "Choose the language",
        "Es el idioma del instalador. Tiro te deja elegir el suyo al abrirlo por primera vez." => "This is the installer's language. Tiro lets you choose its own the first time you open it.",
        "Detectado en este equipo" => "Detected on this computer",
        "Siguiente" => "Next",
        "Vamos a instalar Tiro {} en tu cuenta. No hacen falta permisos de administrador." => "Tiro {} will be installed in your account. No administrator rights are needed.",
        "Licencia" => "License",
        "Tiro es software libre bajo la GNU AGPL v3: puedes usarlo, estudiarlo y compartirlo." => "Tiro is free software under the GNU AGPL v3: you may use it, study it and share it.",
        "He leído y acepto la licencia" => "I have read and accept the license",
        "¿Dónde lo instalo?" => "Where should it go?",
        "Se instala solo para tu cuenta. Escribe otra ruta si la prefieres." => "It is installed for your account only. Type another path if you prefer.",
        "Carpeta" => "Folder",
        "Restablecer" => "Reset",
        "Escribe una ruta completa, como C:\\Tiro." => "Type a whole path, such as C:\\Tiro.",
        "No hay espacio suficiente en ese disco." => "There is not enough space on that drive.",
        "ESPACIO NECESARIO" => "SPACE NEEDED",
        "LIBRE EN ESE DISCO" => "FREE ON THAT DRIVE",
        "Opciones" => "Options",
        "Iniciar Tiro con el sistema" => "Start Tiro when I sign in",
        "Recomendado: si no lo activas, tendrás que abrir Tiro cada vez que quieras dictar." => "Recommended: otherwise you will have to open Tiro each time you want to dictate.",
        "Acceso directo en el escritorio" => "Shortcut on the desktop",
        "Tiro ya queda en el menú Inicio." => "Tiro is in the Start menu either way.",
        "Instalar" => "Install",
        "Tiro está abierto" => "Tiro is open",
        "Para instalar esta versión hay que cerrarlo un momento. Si estás dictando, termina antes de seguir." => "It has to close for a moment to install this version. If you are dictating, finish before you go on.",
        "Cerrar Tiro y seguir" => "Close Tiro and go on",
        "Instalando Tiro" => "Installing Tiro",
        "Copiando archivos" => "Copying files",
        "Tiro está instalado" => "Tiro is installed",
        "Al abrirlo te guía en unos pasos: micrófono, atajo y modelos." => "When you open it, it guides you through a few steps: microphone, shortcut and models.",
        "Abrir Tiro ahora" => "Open Tiro now",
        "No se pudo instalar Tiro" => "Tiro could not be installed",
        "Vuelve a intentarlo. Si sigue sin funcionar, descarga el instalador de nuevo." => "Try again. If it still fails, download the installer again.",
        "Cerrar" => "Close",
        "¿Quitar Tiro de este equipo?" => "Remove Tiro from this computer?",
        "Cerramos Tiro y su motor, y borramos su carpeta y sus accesos directos." => "Tiro and its engine are closed, and its folder and shortcuts are deleted.",
        "Desinstalar" => "Uninstall",
        "Quitando Tiro" => "Removing Tiro",
        "Tiro ya no está en este equipo" => "Tiro is no longer on this computer",
        "Tus ajustes, dictados y modelos siguen en {}." => "Your settings, dictations and models stay in {}.",
        "No se pudo quitar Tiro" => "Tiro could not be removed",
        "Cierra Tiro si sigue abierto y vuelve a intentarlo." => "Close Tiro if it is still open and try again.",
        "Paso {} de {}" => "Step {} of {}",
        "Instalación" => "Installation",
        "Confirmar" => "Confirm",
        "Quitar" => "Remove",
        // The update of Tiro: its notice, what changed and its install window.
        "En 1 hora" => "In 1 hour",
        "En 4 horas" => "In 4 hours",
        "Mañana" => "Tomorrow",
        "En 1 semana" => "In 1 week",
        "Te lo recuerdo en 1 hora." => "I will remind you in 1 hour.",
        "Te lo recuerdo en 4 horas." => "I will remind you in 4 hours.",
        "Te lo recuerdo mañana." => "I will remind you tomorrow.",
        "Te lo recuerdo en una semana." => "I will remind you in a week.",
        "TIRO · ACTUALIZANDO" => "TIRO · UPDATING",
        "TIRO · ACTUALIZACIÓN LISTA" => "TIRO · UPDATE READY",
        "TIRO · VERSIÓN NUEVA" => "TIRO · NEW VERSION",
        "Cerrar: te lo recuerdo mañana" => "Close: remind me tomorrow",
        "Tiro {} está lista" => "Tiro {} is ready",
        "Tiro {} ya salió" => "Tiro {} is out",
        "Ya está descargada. Tarda unos segundos y Tiro se vuelve a abrir solo." => "It is already downloaded. It takes a few seconds and Tiro opens again by itself.",
        "Esta copia de Tiro no se actualiza sola: la nueva se descarga desde su página." => "This copy of Tiro does not update itself: download the new one from its page.",
        "Más tarde" => "Later",
        "¿Cuándo te lo recuerdo?" => "When should I remind you?",
        "← Volver" => "← Back",
        "Volver" => "Back",
        "Mientras tanto, la versión nueva espera en el panel de Tiro y en el menú de la bandeja." => "Meanwhile, the new version waits in Tiro's dashboard and in the tray menu.",
        "Instalando Tiro {}…" => "Installing Tiro {}…",
        "Tiro se cierra unos segundos y se abre solo." => "Tiro closes for a few seconds and opens again by itself.",
        "Atajos, tema y versiones" => "Shortcuts, theme and versions",
        "Versiones" => "Versions",
        "Tienes Tiro {}. Qué cambió en cada versión." => "You have Tiro {}. What changed in each version.",
        "Ver versiones" => "See versions",
        "FUNCIÓN" => "FEATURE",
        "RENDIMIENTO" => "PERFORMANCE",
        "CORRECCIÓN" => "FIX",
        "Sin cambios que contar en esta versión." => "Nothing to tell in this version.",
        "Tiro se actualizó" => "Tiro was updated",
        "Ya tienes la versión nueva. Todo sigue como lo dejaste." => "You have the new version. Everything is as you left it.",
        "Todas las versiones" => "All versions",
        "Entendido" => "Got it",
        "← Ajustes" => "← Settings",
        "AJUSTES · VERSIONES" => "SETTINGS · VERSIONS",
        "Qué cambió" => "What changed",
        "Aún no hay notas: Tiro las trae cuando busca una versión nueva." => "No notes yet: Tiro brings them when it looks for a new version.",
        "hecho" => "done",
        "La actualización no terminó" => "The update did not finish",
        "Abriendo Tiro" => "Opening Tiro",
        "Actualizando Tiro" => "Updating Tiro",
        "Cerrando Tiro" => "Closing Tiro",
        "Instalando la versión nueva" => "Installing the new version",
        "No hace falta hacer nada. Tus ajustes, tu vocabulario y tus modelos se quedan." => "Nothing to do. Your settings, your vocabulary and your models stay.",
        "No se pudo instalar la versión nueva. La que tenías sigue aquí." => "The new version could not be installed. The one you had is still here.",
        // Caps Lock, and the widget at rest and while dictating.
        "Bloq Mayús" => "Caps Lock",
        "¿Descartar el dictado?" => "Discard the dictation?",
        "Seguir" => "Keep going",
        "Dictado cancelado" => "Dictation cancelled",
        "Descartar · Esc" => "Discard · Esc",
        "Terminar · {}" => "Finish · {}",
        "dos veces para empezar y una para terminar, o mantenlo pulsado" => "twice to start and once to finish, or hold it down",
        "Toca dos veces para empezar y una para terminar, o mantenlo pulsado mientras hablas. Las mayúsculas no cambian." => "Tap twice to start and once to finish, or hold it down while you speak. Capitals stay as they were.",
        "Funciona desde cualquier ventana. Tócalo dos veces para empezar y una para terminar, o mantenlo pulsado mientras hablas. Las mayúsculas no cambian." => "Works from any window. Tap it twice to start and once to finish, or hold it down while you speak. Capitals stay as they were.",
        "dos veces y di una frase. Tócalo una vez para terminar." => "twice and say a sentence. Tap it once to finish.",
        _ => es,
    }
}
