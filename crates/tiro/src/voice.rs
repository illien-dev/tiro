//! What the keyboard would have done, said: the owner's words put right, a saved text by
//! its trigger, a paragraph break, a key at the end of the dictation, a dictation that is
//! only an order ("deshaz eso"), and a change dictated over a text. Pure text in, text and a
//! key out; the app sends the key.

use crate::insert::Key;
use crate::settings::{Polish, Settings};

/// A dictation that is nothing but one of these presses its key instead of writing.
const ORDERS: &[(&str, Key)] = &[
    ("pulsa enter|presiona enter|pulsa intro|dale enter|press enter|envialo|send it", Key::Enter),
    ("pulsa tab|presiona tab|pulsa tabulador|press tab", Key::Tab),
    ("pulsa escape|presiona escape|press escape", Key::Escape),
    ("pulsa borrar|presiona borrar|press backspace", Key::Backspace),
    ("deshaz eso|deshacer eso|borra eso|undo that|scratch that", Key::Undo),
    ("rehaz eso|rehacer eso|redo that", Key::Redo),
    ("selecciona todo|seleccionar todo|select all", Key::SelectAll),
];
/// At the end of a dictation these press Enter after the text.
const SEND: &str = "pulsa enter|presiona enter|pulsa intro|dale enter|press enter";
/// Said while dictating, these end the dictation: the shortcut's second press, by voice.
const STOP: &str = "fin del dictado|termina el dictado|terminar dictado|stop dictation";
/// Said anywhere, these break the paragraph or the line. "Nueva línea" is left out: it is
/// said of other things ("una nueva línea de negocio").
const PARAGRAPH: &str = "punto y aparte|nuevo parrafo|new paragraph";
const LINE: &str = "salto de linea|new line";
/// Sounds that are never a word, in Spanish or English.
const FILLERS: &str = "eh|ehh|em|emm|mm|mmm|hmm|um|umm|uh|uhh";
/// How a change over a text begins and what splits its two halves.
const CHANGE: &str = "cambia|cambiar|reemplaza|reemplazar|sustituye|sustituir|replace|change";
const CHANGE_BY: &str = "por|with|to";

const PARAGRAPH_MARK: &str = "\u{1}";
const LINE_MARK: &str = "\u{2}";

/// A term this short is never guessed at: one letter off is another word.
const FUZZY_MIN: usize = 6;
/// How alike what was said and a term must be for the term to be written.
const FUZZY: f64 = 0.8;
/// How alike a word and what it was corrected to must be for the pair to be a word misheard
/// and not another word chosen.
const MISHEARD: f64 = 0.4;

/// What a dictation becomes.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// It was an order: this key, no text.
    Order(Key),
    Text {
        text: String,
        /// The same without the polish, when the polish changed it: the way back.
        raw: Option<String>,
        /// The key to press after inserting it.
        then: Option<Key>,
    },
}

/// Makes of what was `heard` (and its `polished` form) what will be inserted, by the
/// settings of this dictation: its dictionary, its saved texts, whether the spoken keys are
/// on. Without a polished text, and unless the owner asked for the text as it is
/// ([`Polish::Off`]), the sounds that are no word go.
pub fn said(heard: &str, polished: Option<&str>, st: &Settings) -> Said {
    let keys = st.voice_keys;
    let heard = if keys { tail(heard, STOP).unwrap_or_else(|| heard.to_string()) } else { heard.to_string() };
    if keys {
        if let Some(key) = order(&heard) {
            return Said::Order(key);
        }
    }
    if let Some(text) = snippet(&heard, &st.snippets) {
        return Said::Text { text, raw: None, then: None };
    }
    let finish = |t: &str| {
        let t = replace(t, &st.dictionary);
        if !keys {
            return (t, None);
        }
        let t = breaks(&tail(&t, STOP).unwrap_or(t));
        match tail(&t, SEND) {
            Some(kept) => (kept, Some(Key::Enter)),
            None => (t, None),
        }
    };
    let (raw, raw_then) = finish(&heard);
    match polished {
        Some(p) => {
            let (text, then) = finish(p);
            let raw = (raw != text).then_some(raw);
            Said::Text { text, raw, then: then.or(raw_then) }
        }
        None if st.polish == Polish::Off => Said::Text { text: raw, raw: None, then: raw_then },
        None => Said::Text { text: fillers(&raw), raw: None, then: raw_then },
    }
}

/// Lowercase, without accents: how spoken words are compared.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// The words of `s`, folded.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(fold).collect()
}

/// `text` as runs of letters and digits (`true`) and what lies between them.
fn tokens(text: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut word = None;
    for (i, c) in text.char_indices() {
        let w = c.is_alphanumeric();
        if word.is_some_and(|was| was != w) {
            out.push((!w, &text[start..i]));
            start = i;
        }
        word = Some(w);
    }
    if let Some(w) = word {
        out.push((w, &text[start..]));
    }
    out
}

/// Edit distance between two runs of letters.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diag + usize::from(x != y)).min(above + 1).min(row[j] + 1);
            diag = above;
        }
    }
    row[b.len()]
}

/// How alike two folded runs of letters are, 0 to 1.
fn alike(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - distance(&a, &b) as f64 / longest as f64
}

/// Where the words of `form` are said in a row from token `i` on (any case, with or without
/// accents, only spaces between them): the token after the last one.
fn said_at(toks: &[(bool, &str)], i: usize, form: &[String]) -> Option<usize> {
    let mut k = i;
    for (n, w) in form.iter().enumerate() {
        if n > 0 {
            if toks.get(k).is_none_or(|t| !t.1.trim().is_empty()) {
                return None;
            }
            k += 1;
        }
        if toks.get(k).is_none_or(|t| !t.0 || fold(t.1) != *w) {
            return None;
        }
        k += 1;
    }
    (!form.is_empty()).then_some(k)
}

/// Puts `to` wherever the words of one of the forms are said; the longest form wins.
fn replace_phrases(text: &str, pairs: &[(Vec<String>, &str)]) -> String {
    let toks = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < toks.len() {
        let best = pairs
            .iter()
            .filter_map(|(form, to)| said_at(&toks, i, form).map(|end| (end, *to)))
            .max_by_key(|(end, _)| *end);
        match best {
            Some((end, to)) if toks[i].0 => {
                out.push_str(to);
                i = end;
            }
            _ => {
                out.push_str(toks[i].1);
                i += 1;
            }
        }
    }
    out
}

/// The dictionary's lines: each term and the ways it is heard.
fn entries(dictionary: &str) -> Vec<(&str, Vec<&str>)> {
    dictionary
        .lines()
        .filter_map(|line| {
            let (term, heard) = line.split_once('=').unwrap_or((line, ""));
            let term = term.trim();
            (!term.is_empty()).then(|| (term, heard.split('|').map(str::trim).filter(|h| !h.is_empty()).collect()))
        })
        .collect()
}

/// The dictionary as the screen that edits it shows it: each term and the ways it is heard.
pub fn dictionary_list(dictionary: &str) -> Vec<(String, Vec<String>)> {
    entries(dictionary).into_iter().map(|(t, h)| (t.to_string(), h.into_iter().map(str::to_string).collect())).collect()
}

/// The dictionary written back from its list, a term to a line: `Term=heard|heard`.
pub fn dictionary_text(list: &[(String, Vec<String>)]) -> String {
    let line = |(t, h): &(String, Vec<String>)| if h.is_empty() { t.clone() } else { format!("{t}={}", h.join("|")) };
    list.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The saved texts as (trigger, text), the text with its line breaks. Read back exactly as
/// [`snippet_text`] wrote them, so a field bound to them keeps every space typed.
pub fn snippet_list(snippets: &str) -> Vec<(String, String)> {
    snippets
        .lines()
        .filter_map(|line| {
            let (t, x) = line.split_once("=>")?;
            Some((t.strip_suffix(' ').unwrap_or(t).to_string(), x.strip_prefix(' ').unwrap_or(x).replace("\\n", "\n")))
        })
        .collect()
}

/// The saved texts written back from their list: `trigger => text`, `\n` for a line break.
pub fn snippet_text(list: &[(String, String)]) -> String {
    let line = |(t, x): &(String, String)| format!("{} => {}", t.replace("=>", "").replace('\n', " "), x.replace('\n', "\\n"));
    list.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The terms the engine is given for one dictation: the dictionary's lines as it reads them
/// (`Term=heard|heard`), and the words of the title of the window the text goes to (a file,
/// a project, a person). The polish is shown those that sound like what was said.
pub fn terms(dictionary: &str, title: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = entries(dictionary)
        .iter()
        .map(|(term, heard)| if heard.is_empty() { term.to_string() } else { format!("{term}={}", heard.join("|")) })
        .collect();
    let named = title.unwrap_or_default().split(|c: char| c.is_whitespace() || "|/\\()[]\u{2014}\u{2013}\u{b7}".contains(c));
    for word in named.map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).take(24) {
        let known = out.iter().any(|t| t.eq_ignore_ascii_case(word));
        if word.chars().count() >= 3 && word.chars().any(char::is_alphabetic) && !word.contains('=') && !known {
            out.push(word.to_string());
        }
    }
    out
}

/// Writes each term of the dictionary where one of the ways it is heard was said, and where
/// something said is all but the term itself ("whisper flow" for Wispr Flow). Works without
/// the polish, and after it.
pub fn replace(text: &str, dictionary: &str) -> String {
    let entries = entries(dictionary);
    if entries.is_empty() {
        return text.to_string();
    }
    let pairs: Vec<(Vec<String>, &str)> = entries
        .iter()
        .flat_map(|(term, heard)| heard.iter().map(move |h| (words(h), *term)))
        .collect();
    let text = if pairs.is_empty() { text.to_string() } else { replace_phrases(text, &pairs) };
    let names: Vec<(String, &str)> = entries
        .iter()
        .map(|(term, _)| (words(term).concat(), *term))
        .filter(|(sound, _)| sound.chars().count() >= FUZZY_MIN)
        .collect();
    if names.is_empty() {
        return text;
    }
    let toks = tokens(&text);
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    'next: while i < toks.len() {
        if toks[i].0 {
            // One to three words in a row, the longest run first.
            for n in (1..=3).rev() {
                let end = i + 2 * n - 1;
                let run = toks.get(i..end).filter(|run| {
                    run.iter().enumerate().all(|(k, t)| if k % 2 == 0 { t.0 } else { t.1.trim().is_empty() })
                });
                let Some(run) = run else { continue };
                let said: String = run.iter().filter(|t| t.0).map(|t| fold(t.1)).collect();
                if names.iter().any(|(sound, _)| *sound == said) {
                    break;
                }
                let near = names.iter().find(|(sound, _)| {
                    sound.chars().next() == said.chars().next() && alike(sound, &said) >= FUZZY
                });
                if let Some((_, term)) = near {
                    out.push_str(term);
                    i = end;
                    continue 'next;
                }
            }
        }
        out.push_str(toks[i].1);
        i += 1;
    }
    out
}

/// The dictionary with `term` taught as heard `heard`: on the term's line when it has one.
pub fn teach(dictionary: &str, term: &str, heard: &str) -> String {
    let mut lines: Vec<String> = dictionary.lines().map(str::to_string).collect();
    let line = lines.iter_mut().find(|l| l.split('=').next().is_some_and(|t| t.trim().eq_ignore_ascii_case(term)));
    match line {
        Some(line) if line.contains('=') => line.push_str(&format!("|{heard}")),
        Some(line) => line.push_str(&format!("={heard}")),
        None => lines.push(format!("{term}={heard}")),
    }
    lines.join("\n")
}

/// The word the owner put right in the review, as (heard, written): the text shown and the
/// text used differ in one short run of words that sound alike. A sentence written anew, or
/// one word chosen for another ("martes" for "jueves"), is none.
pub fn correction(shown: &str, used: &str) -> Option<(String, String)> {
    let split = |s: &str| -> Vec<String> {
        s.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).filter(|w| !w.is_empty()).collect()
    };
    let (a, b) = (split(shown), split(used));
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (heard, written) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let sound = |w: &[String]| fold(&w.concat());
    let fits = (1..=3).contains(&heard.len()) && (1..=3).contains(&written.len());
    (fits && sound(heard) != sound(written) && alike(&sound(heard), &sound(written)) >= MISHEARD)
        .then(|| (heard.join(" "), written.join(" ")))
}

/// The saved text whose trigger is the whole of what was said.
pub fn snippet(heard: &str, snippets: &str) -> Option<String> {
    let said = words(heard);
    if said.is_empty() {
        return None;
    }
    snippets.lines().find_map(|line| {
        let (trigger, text) = line.split_once("=>")?;
        (words(trigger) == said && !text.trim().is_empty()).then(|| text.trim().replace("\\n", "\n"))
    })
}

fn is_one_of(said: &[String], table: &str) -> bool {
    table.split('|').any(|alt| alt.split(' ').eq(said.iter().map(String::as_str)))
}

/// The key a dictation asks for when it says nothing else.
pub fn order(heard: &str) -> Option<Key> {
    let said = words(heard);
    ORDERS.iter().find(|(table, _)| is_one_of(&said, table)).map(|(_, key)| *key)
}

/// `text` without the phrase of `table` it ends with; `None` when it ends with none, or is
/// nothing else.
fn tail(text: &str, table: &str) -> Option<String> {
    let toks = tokens(text);
    let word_at: Vec<usize> = toks.iter().enumerate().filter(|(_, t)| t.0).map(|(i, _)| i).collect();
    (2..=3).filter(|n| word_at.len() > *n).find_map(|n| {
        let first = word_at[word_at.len() - n];
        let said: Vec<String> = word_at[word_at.len() - n..].iter().map(|&i| fold(toks[i].1)).collect();
        is_one_of(&said, table).then(|| {
            let kept: String = toks[..first].iter().map(|t| t.1).collect();
            kept.trim_end_matches([' ', ',', '\n']).to_string()
        })
    })
}

/// Takes "pulsa enter" off the end of `text`: the text without it, and Enter.
pub fn tail_key(text: &str) -> (String, Option<Key>) {
    match tail(text, SEND) {
        Some(kept) => (kept, Some(Key::Enter)),
        None => (text.to_string(), None),
    }
}

/// `heard` without the words that ended the dictation, when it ends with them.
pub fn without_stop(heard: &str) -> String {
    tail(heard, STOP).unwrap_or_else(|| heard.to_string())
}

/// Whether what is heard so far ends with the words that end a dictation.
pub fn ends_dictation(live: &str) -> bool {
    let said = words(live);
    (2..=3).any(|n| said.len() >= n && is_one_of(&said[said.len() - n..], STOP))
}

/// "Punto y aparte" becomes a paragraph break and "salto de línea" a line break; the
/// punctuation the phrase was written with goes, and what follows starts with a capital.
pub fn breaks(text: &str) -> String {
    let pairs: Vec<(Vec<String>, &str)> = PARAGRAPH
        .split('|')
        .map(|p| (words(p), PARAGRAPH_MARK))
        .chain(LINE.split('|').map(|p| (words(p), LINE_MARK)))
        .collect();
    let marked = replace_phrases(text, &pairs);
    if !marked.contains(['\u{1}', '\u{2}']) {
        return marked;
    }
    let mut out = String::with_capacity(marked.len());
    let mut after_break = false;
    for c in marked.chars() {
        let mark = c == '\u{1}' || c == '\u{2}';
        if mark {
            out.truncate(out.trim_end_matches([' ', ',']).len());
            if !out.is_empty() {
                out.push_str(if c == '\u{1}' { "\n\n" } else { "\n" });
            }
            after_break = true;
        } else if after_break && matches!(c, ' ' | '.' | ',' | ';' | ':') {
        } else if after_break {
            out.extend(c.to_uppercase());
            after_break = false;
        } else {
            out.push(c);
        }
    }
    out.trim_end().to_string()
}

/// `text` without the sounds that are no word ("eh", "um") and with a word said three times
/// or more in a row written once: what the polish would take out first, for a text that had
/// no polish.
pub fn fillers(text: &str) -> String {
    let toks = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < toks.len() {
        let (word, t) = toks[i];
        if !word {
            out.push_str(t);
            i += 1;
            continue;
        }
        let folded = fold(t);
        // How many times in a row the word is said, and where the run ends.
        let (mut times, mut end) = (1, i + 1);
        while said_at(&toks, end + 1, std::slice::from_ref(&folded)).is_some() && toks[end].1.trim().is_empty() {
            times += 1;
            end += 2;
        }
        if is_one_of(std::slice::from_ref(&folded), FILLERS) {
            // The filler goes with the comma and the space after it.
            let after = toks.get(end).map(|t| t.1).unwrap_or_default();
            let rest = after.trim_start_matches("...").trim_start_matches([',', '\u{2026}', ' ']);
            let starts = out.trim_end().is_empty() || out.trim_end().ends_with(['.', '?', '!', '\n']);
            let mut next = end + usize::from(end < toks.len());
            if !rest.is_empty() {
                if rest.starts_with(['.', '?', '!', ';', ':']) {
                    out.truncate(out.trim_end().len());
                }
                out.push_str(rest);
            } else if starts {
                // What follows starts the sentence the filler started.
                if let Some(t) = toks.get(next).filter(|t| t.0) {
                    let mut chars = t.1.chars();
                    out.extend(chars.next().map(|c| c.to_uppercase().to_string()));
                    out.push_str(chars.as_str());
                    next += 1;
                }
            }
            i = next;
        } else if times >= 3 {
            out.push_str(t);
            i = end;
        } else {
            out.push_str(t);
            i += 1;
        }
    }
    out.trim().to_string()
}

/// A change said over `base` that needs no model: "cambia martes por jueves", "en
/// mayúsculas", "en minúsculas". `None` for any other, and when it changes nothing.
pub fn edit(base: &str, instruction: &str) -> Option<String> {
    let said = words(instruction);
    let changed = if is_one_of(&said, "en mayusculas|todo en mayusculas|mayusculas|uppercase|all caps") {
        base.to_uppercase()
    } else if is_one_of(&said, "en minusculas|todo en minusculas|minusculas|lowercase") {
        base.to_lowercase()
    } else {
        let toks = tokens(instruction);
        let at: Vec<usize> = toks.iter().enumerate().filter(|(_, t)| t.0).map(|(i, _)| i).collect();
        if said.len() < 4 || !is_one_of(&said[..1], CHANGE) {
            return None;
        }
        let by = (2..said.len() - 1).find(|&k| is_one_of(&said[k..k + 1], CHANGE_BY))?;
        let from = said[1..by].to_vec();
        let to: String = toks[at[by + 1]..].iter().map(|t| t.1).collect();
        replace_phrases(base, &[(from, to.trim_end_matches(|c: char| !c.is_alphanumeric()))])
    };
    (changed != base).then_some(changed)
}

/// A stretch of the text after a change, against the text before: words both have, or words
/// that went (`old`) and the ones that came in their place (`new`). Each word keeps the space
/// after it, so the pieces' `Same` and `new` parts, joined, are the text after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Same(String),
    Change { old: String, new: String },
}

/// The words of `a` that changed to make `b`, for the review to show where a change fell.
/// Words are compared without their spacing; the ends both share are taken off first, and a
/// middle longer than `MAX` words a side is not compared at all (`None`): it shows at once.
pub fn changes(a: &str, b: &str) -> Option<Vec<Piece>> {
    const MAX: usize = 400;
    let split = |s: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (i, part) in s.split_inclusive(char::is_whitespace).enumerate() {
            match out.last_mut() {
                // A run of spaces stays with the word before it.
                Some(last) if i > 0 && part.trim().is_empty() => last.push_str(part),
                _ => out.push(part.to_string()),
            }
        }
        out
    };
    let (x, y) = (split(a), split(b));
    let same = |i: usize, j: usize| x[i].trim() == y[j].trim();
    let mut head = 0;
    while head < x.len() && head < y.len() && same(head, head) {
        head += 1;
    }
    let mut tail = 0;
    while tail < x.len() - head && tail < y.len() - head && same(x.len() - 1 - tail, y.len() - 1 - tail) {
        tail += 1;
    }
    let (xm, ym) = (&x[head..x.len() - tail], &y[head..y.len() - tail]);
    if xm.len() > MAX || ym.len() > MAX {
        return None;
    }
    // The longest run of words both middles keep, from the end: lcs[i][j] for xm[i..], ym[j..].
    let (n, m) = (xm.len(), ym.len());
    let mut lcs = vec![0_u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[at(i, j)] = if xm[i].trim() == ym[j].trim() {
                lcs[at(i + 1, j + 1)] + 1
            } else {
                lcs[at(i + 1, j)].max(lcs[at(i, j + 1)])
            };
        }
    }
    let mut pieces = Vec::new();
    let mut push = |p: Piece| match (pieces.last_mut(), p) {
        (Some(Piece::Same(s)), Piece::Same(t)) => s.push_str(&t),
        (Some(Piece::Change { old, new }), Piece::Change { old: o, new: w }) => {
            old.push_str(&o);
            new.push_str(&w);
        }
        (_, p) => pieces.push(p),
    };
    for w in &y[..head] {
        push(Piece::Same(w.clone()));
    }
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && xm[i].trim() == ym[j].trim() {
            push(Piece::Same(ym[j].clone()));
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[at(i, j + 1)] >= lcs[at(i + 1, j)]) {
            push(Piece::Change { old: String::new(), new: ym[j].clone() });
            j += 1;
        } else {
            push(Piece::Change { old: xm[i].clone(), new: String::new() });
            i += 1;
        }
    }
    for w in &y[y.len() - tail..] {
        push(Piece::Same(w.clone()));
    }
    Some(pieces)
}
