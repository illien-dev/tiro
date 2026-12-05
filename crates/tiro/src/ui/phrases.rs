//! What the widget says while a long polish runs (on a CPU it can take seconds): short lines
//! about the kind of work the polish does, in a random order, none twice until all have been
//! shown. They say what the polish does in general, never how far along it is, so none says
//! it is nearly done. Each language has its own line, not a word-for-word translation: the
//! English ones speak of English spelling and fillers.

use crate::lang::{Lang, current};
use std::time::Duration;

/// How long the polish runs before the first line: on a GPU it is over by then.
pub const FIRST_AFTER: Duration = Duration::from_millis(1500);
/// How long each line stays.
pub const EVERY: Duration = Duration::from_millis(2400);
/// The most characters a line has, so it fits the pill without widening it.
pub const MAX_CHARS: usize = 24;

/// The lines, Spanish and English.
pub const PHRASES: [(&str, &str); 109] = [
    ("Puliendo el texto…", "Polishing the text…"),
    ("Mejorando la ortografía…", "Fixing the spelling…"),
    ("Corrigiendo gramática…", "Fixing the grammar…"),
    ("Poniendo las tildes…", "Dotting the i's…"),
    ("Ajustando la puntuación…", "Tuning punctuation…"),
    ("Revisando las comas…", "Checking the commas…"),
    ("Cerrando los signos…", "Closing the quotes…"),
    ("Abriendo los ¿ y ¡…", "Minding the apostrophes…"),
    ("Quitando muletillas…", "Dropping filler words…"),
    ("Borrando los «eh»…", "Removing the \"um\"s…"),
    ("Ordenando las frases…", "Ordering the sentences…"),
    ("Uniendo las ideas…", "Joining the ideas…"),
    ("Separando párrafos…", "Splitting paragraphs…"),
    ("Afinando el tono…", "Tuning the tone…"),
    ("Buscando la palabra…", "Finding the right word…"),
    ("Revisando concordancias…", "Checking agreement…"),
    ("Cuadrando los tiempos…", "Aligning the tenses…"),
    ("Puliendo los verbos…", "Polishing the verbs…"),
    ("Ajustando mayúsculas…", "Fixing capitals…"),
    ("Limpiando repeticiones…", "Cutting repetitions…"),
    ("Leyendo de nuevo…", "Reading it again…"),
    ("Dando forma al texto…", "Shaping the text…"),
    ("Comprobando los acentos…", "Checking each letter…"),
    ("Arreglando el orden…", "Fixing the word order…"),
    ("Afinando los detalles…", "Minding the details…"),
    ("Repasando la sintaxis…", "Reviewing the syntax…"),
    ("Corrigiendo erratas…", "Fixing typos…"),
    ("Puliendo cada frase…", "Polishing each line…"),
    ("Igualando el estilo…", "Evening out the style…"),
    ("Revisando los nombres…", "Checking the names…"),
    ("Ajustando los números…", "Writing the numbers…"),
    ("Formateando listas…", "Formatting lists…"),
    ("Poniendo los puntos…", "Placing the periods…"),
    ("Cuidando las comas…", "Minding the commas…"),
    ("Quitando lo que sobra…", "Trimming the extras…"),
    ("Ordenando las ideas…", "Lining up the ideas…"),
    ("Limando asperezas…", "Smoothing rough edges…"),
    ("Dándole claridad…", "Adding clarity…"),
    ("Ganando claridad…", "Making it clearer…"),
    ("Sacando brillo…", "Buffing it up…"),
    ("Releyendo con calma…", "Rereading calmly…"),
    ("Entre la b y la v…", "Affect or effect…"),
    ("Haber o a ver…", "Then or than…"),
    ("Revisando los porqués…", "Who or whom…"),
    ("La tilde de «qué»…", "Fewer or less…"),
    ("Sino o si no…", "Lie or lay…"),
    ("Sin dobles espacios…", "No double spaces…"),
    ("Cerrando paréntesis…", "Closing parentheses…"),
    ("Respetando tu voz…", "Keeping your voice…"),
    ("Manteniendo tu estilo…", "Keeping your style…"),
    ("Sin cambiar tu idea…", "Keeping your meaning…"),
    ("Ajustando el ritmo…", "Adjusting the rhythm…"),
    ("Acortando frases…", "Shortening sentences…"),
    ("Ordenando el párrafo…", "Tidying the paragraph…"),
    ("Revisando signos…", "Checking the marks…"),
    ("Afinando las pausas…", "Tuning the pauses…"),
    ("Comas en su sitio…", "Commas in place…"),
    ("Puntos y aparte…", "New paragraph here…"),
    ("Mayúscula tras punto…", "Capital after a period…"),
    ("Revisando el género…", "Checking pronouns…"),
    ("Singular o plural…", "Singular or plural…"),
    ("Revisando los verbos…", "Checking the verbs…"),
    ("Revisando otra vez…", "One more look…"),
    ("Mirando con lupa…", "Looking closely…"),
    ("Puliendo el acabado…", "Polishing the finish…"),
    ("Retocando el texto…", "Touching it up…"),
    ("Puliendo los bordes…", "Sanding the edges…"),
    ("Limpiando el dictado…", "Cleaning the dictation…"),
    ("Afinando la redacción…", "Refining the wording…"),
    ("Mejorando la fluidez…", "Improving the flow…"),
    ("Revisando la coherencia…", "Checking it holds up…"),
    ("Enlazando oraciones…", "Linking sentences…"),
    ("Eligiendo conectores…", "Picking transitions…"),
    ("Quitando «o sea»…", "Dropping \"you know\"…"),
    ("Quitando «bueno»…", "Dropping \"so\"…"),
    ("Quitando «este»…", "Dropping \"like\"…"),
    ("Fuera los «pues»…", "Out with \"basically\"…"),
    ("Ajustando los saltos…", "Fixing line breaks…"),
    ("Revisando las comillas…", "Checking the quotes…"),
    ("Repasando los guiones…", "Checking the hyphens…"),
    ("Escribiendo cifras…", "Writing out figures…"),
    ("Fechas y horas en orden…", "Fixing dates and times…"),
    ("Revisando siglas…", "Checking acronyms…"),
    ("Mayúsculas en nombres…", "Capitalizing names…"),
    ("Corrigiendo homófonos…", "Sorting homophones…"),
    ("Hay, ahí o ay…", "There, their, they're…"),
    ("Echo o hecho…", "Its or it's…"),
    ("Tuvo o tubo…", "Your or you're…"),
    ("Vaya, valla o baya…", "To, too or two…"),
    ("Más o mas…", "Lose or loose…"),
    ("Solo, sin tilde…", "Whose or who's…"),
    ("Él o el…", "Accept or except…"),
    ("Tú o tu…", "Principal or principle…"),
    ("Sé o se…", "Brake or break…"),
    ("Dé o de…", "Peace or piece…"),
    ("Aún o aun…", "Weather or whether…"),
    ("Por qué o porque…", "Advice or advise…"),
    ("Si o sí…", "Past or passed…"),
    ("Mi o mí…", "Cite, site or sight…"),
    ("Pensando en cada coma…", "Weighing every comma…"),
    ("Dejándolo impecable…", "Making it spotless…"),
    ("Ordenando la lista…", "Tidying the list…"),
    ("Cuidando el registro…", "Matching the register…"),
    ("Puliendo con cariño…", "Polishing with care…"),
    ("Un momento más…", "One moment more…"),
    ("Trabajando en local…", "Working locally…"),
    ("Todo en tu equipo…", "All on your computer…"),
    ("Sin salir de tu PC…", "Never leaving your PC…"),
    ("Leyendo entre líneas…", "Reading between lines…"),
];

/// Line `i` of [`PHRASES`] in the interface's language.
pub fn phrase(i: usize) -> &'static str {
    let (es, en) = PHRASES[i];
    if current() == Lang::En { en } else { es }
}

/// The lines in a random order, each once a round: when all have been drawn they are shuffled
/// again, and the first of the new round is never the last one shown. The round goes on from
/// one dictation to the next.
pub struct Deck {
    order: Vec<u8>,
    next: usize,
    seed: u64,
}

impl Default for Deck {
    fn default() -> Deck {
        use std::hash::BuildHasher;
        // A random seed from std: each `RandomState` is keyed apart.
        Deck::seeded(std::collections::hash_map::RandomState::new().hash_one(0_u8))
    }
}

impl Deck {
    /// A deck shuffled from `seed`, for tests that want the same order every run.
    pub fn seeded(seed: u64) -> Deck {
        Deck { order: Vec::new(), next: 0, seed: seed | 1 }
    }

    /// The index in [`PHRASES`] of the next line.
    pub fn draw(&mut self) -> usize {
        if self.next >= self.order.len() {
            let last = self.order.last().copied();
            self.order = (0..PHRASES.len() as u8).collect();
            for i in (1..self.order.len()).rev() {
                let j = (self.random() % (i as u64 + 1)) as usize;
                self.order.swap(i, j);
            }
            if self.order.first().copied() == last {
                let end = self.order.len() - 1;
                self.order.swap(0, end);
            }
            self.next = 0;
        }
        self.next += 1;
        self.order[self.next - 1] as usize
    }

    /// xorshift64: enough to shuffle a hundred lines.
    fn random(&mut self) -> u64 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        x
    }
}
