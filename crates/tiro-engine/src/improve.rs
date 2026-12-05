//! The improver: what is done to a dictation, or to a typed text, around the model.
//!
//! ```text
//! protect -> tier -> pieces -> [candidates -> prompt -> model -> accept -> repair -> veto] -> restore
//! ```
//!
//! Everything here is deterministic; the model is asked through a closure. It was settled on a
//! benchmark of 186 texts and 9 coding tasks given to an agent
//! (`docs/reports/2026-11-improve-bench.md`), whose Python (`improve.py`) this follows step
//! by step: `tests/improve.rs` replays every answer the model gave there and expects the same
//! text.

use crate::polish;

/// The marker a protected span is replaced by: `⟦1⟧`.
pub const OPEN: char = '⟦';
pub const CLOSE: char = '⟧';

/// Up to this many words the model is not asked: there is nothing to tidy in "sí, hazlo".
pub const SKIP_MAX: usize = 3;
/// Up to this many words a text is short (one or two sentences), then medium (paragraphs
/// and lists), then long.
pub const SHORT_MAX: usize = 40;
pub const MEDIUM_MAX: usize = 150;
/// A text of more words than this is improved in pieces of about [`PIECE_AIM`], cut at
/// sentence ends: past it the model starts to drop what was said (4 of 75 details lost in
/// 1400 words asked whole, none in pieces).
pub const PIECE_MAX: usize = 300;
pub const PIECE_AIM: usize = 220;
const PIECE_TAIL: usize = 60;

/// How many terms the model is shown.
pub const MAX_TERMS: usize = 8;
/// The least likeness of sound for a term to be a candidate.
const SOUND_MIN: f64 = 0.78;
/// How many adjacent words a term is compared with.
const SPAN: usize = 3;

/// The least share of the answer's words (of four letters or more) that must be close to a
/// word of the input: a translation or an answer stays far below it.
const SUPPORT_MIN: f64 = 0.65;
/// How close two words must be to count as the same word.
const SAME_WORD: f64 = 0.7;
/// The room an answer gains for list markers and line breaks, in characters.
const SLACK: usize = 24;
/// A substitution of up to this many words, on each side, may be undone.
const VETO_SPAN: usize = 3;
/// The least likeness of sound that makes a substitution a word heard wrong, put right.
const VETO_SOUND: f64 = 0.5;

/// How long a text is, for the form its improvement takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// One to three words: the model is not asked.
    Skip,
    Short,
    Medium,
    Long,
}

impl Tier {
    /// The shortest and the longest an answer may be, as shares of the input's characters.
    fn bounds(self) -> (f64, f64) {
        match self {
            Tier::Long => (0.35, 1.25),
            _ => (0.3, 1.3),
        }
    }
}

/// The language a text is in, of the two the prompt tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

// --- letters and words -----------------------------------------------------------------------

/// A letter in lowercase without its accent (ñ becomes n).
fn fold_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().map(|c| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    })
}

/// `s` in lowercase without accents.
pub fn fold(s: &str) -> String {
    s.chars().flat_map(fold_char).collect()
}

/// Where the marker that opens at `i` closes, when `chars[i]` opens one.
fn marker_end(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&OPEN) {
        return None;
    }
    chars[i..].iter().position(|&c| c == CLOSE).map(|n| i + n)
}

/// The words of `s` for comparison: lowercase runs of letters and digits. A marker is not
/// a word.
pub fn words(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let (mut out, mut cur, mut i) = (Vec::new(), String::new(), 0);
    while i < chars.len() {
        if let Some(end) = marker_end(&chars, i).filter(|&end| end > 0) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            i = end + 1;
            continue;
        }
        let c = chars[i];
        if c.is_alphanumeric() {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        i += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The tokens of `chars` as (start, end): a marker, or letters, digits and underscores with
/// a single `.`, `'`, `’` or `-` inside when a letter or digit follows it.
fn tokens(chars: &[char]) -> Vec<(usize, usize)> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (mut out, mut i, n) = (Vec::new(), 0, chars.len());
    while i < n {
        let c = chars[i];
        if c == OPEN {
            if let Some(j) = marker_end(chars, i) {
                if j > i + 1 && chars[i + 1..j].iter().all(char::is_ascii_digit) {
                    out.push((i, j + 1));
                    i = j + 1;
                    continue;
                }
            }
        }
        if part(c) {
            let mut j = i + 1;
            while j < n
                && (part(chars[j])
                    || (matches!(chars[j], '.' | '\'' | '’' | '-')
                        && j + 1 < n
                        && part(chars[j + 1])))
            {
                j += 1;
            }
            out.push((i, j));
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

fn text_of(chars: &[char], span: (usize, usize)) -> String {
    chars[span.0..span.1].iter().collect()
}

/// Edit distance between two sequences.
pub fn levenshtein<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    crate::glossary::levenshtein(a, b)
}

/// One minus the edit distance over the longer length; 0 for two empty strings.
fn alike(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    alike_chars(&a, &b)
}

fn alike_chars(a: &[char], b: &[char]) -> f64 {
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    1.0 - levenshtein(a, b) as f64 / longest as f64
}

// --- tiers and pieces ------------------------------------------------------------------------

/// `text` with each marker replaced by a space.
fn strip_markers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < chars.len() {
        if let Some(end) = marker_end(&chars, i).filter(|&end| end > 0) {
            out.push(' ');
            i = end + 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// How many words `text` has, its markers aside.
pub fn count_words(text: &str) -> usize {
    strip_markers(text).split_whitespace().count()
}

pub fn tier_of(text: &str) -> Tier {
    match count_words(text) {
        n if n <= SKIP_MAX => Tier::Skip,
        n if n <= SHORT_MAX => Tier::Short,
        n if n <= MEDIUM_MAX => Tier::Medium,
        _ => Tier::Long,
    }
}

/// `text` as (unit, gap) pairs: a unit ends after `.`, `!` or `?` followed by whitespace, or
/// at a line break; the gap is the whitespace that follows it, kept so that the text can be
/// put back together as it was.
fn sentences(text: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut start, mut i): (Vec<(String, String)>, usize, usize) = (Vec::new(), 0, 0);
    while i < chars.len() {
        let stop = matches!(chars[i], '.' | '!' | '?')
            && chars.get(i + 1).is_some_and(|c| c.is_whitespace());
        if stop || chars[i] == '\n' {
            let end = if stop { i + 1 } else { i };
            let mut j = end;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let gap = text_of(&chars, (end, j));
            if end > start {
                out.push((text_of(&chars, (start, end)), gap));
            } else if let Some(last) = out.last_mut() {
                last.1.push_str(&gap);
            }
            start = j;
            i = j;
            continue;
        }
        i += 1;
    }
    if start < chars.len() {
        out.push((text_of(&chars, (start, chars.len())), String::new()));
    }
    out
}

/// `text` in pieces of about [`PIECE_AIM`] words, cut at sentence ends and line breaks,
/// when it has more than [`PIECE_MAX`]; a last piece of few words joins the one before.
/// Inside a piece the text is as it was given, line breaks included. A unit longer than a
/// piece (speech with no stop in it) is cut by words.
pub fn pieces(text: &str) -> Vec<String> {
    if text.split_whitespace().count() <= PIECE_MAX {
        return vec![text.to_string()];
    }
    let mut units: Vec<(String, String)> = Vec::new();
    for (sentence, gap) in sentences(text) {
        let ws: Vec<&str> = sentence.split_whitespace().collect();
        if ws.len() <= PIECE_MAX {
            units.push((sentence, gap));
        } else {
            let chunks: Vec<String> = ws.chunks(PIECE_AIM).map(|chunk| chunk.join(" ")).collect();
            let last = chunks.len() - 1;
            for (k, chunk) in chunks.into_iter().enumerate() {
                units.push((
                    chunk,
                    if k == last {
                        gap.clone()
                    } else {
                        " ".to_string()
                    },
                ));
            }
        }
    }
    let (mut out, mut cur, mut n): (Vec<String>, String, usize) = (Vec::new(), String::new(), 0);
    // The gap after the last unit, and the one the piece being filled was cut at.
    let (mut last_gap, mut before) = (String::new(), String::new());
    for (unit, gap) in units {
        let k = unit.split_whitespace().count();
        if !cur.is_empty() && n + k > PIECE_AIM {
            out.push(std::mem::take(&mut cur));
            n = 0;
        }
        if cur.is_empty() {
            before = std::mem::take(&mut last_gap);
        } else {
            cur.push_str(&last_gap);
        }
        cur.push_str(&unit);
        last_gap = gap;
        n += k;
    }
    if !cur.is_empty() {
        match out.last_mut() {
            Some(last) if n < PIECE_TAIL => {
                last.push_str(&before);
                last.push_str(&cur);
            }
            _ => out.push(cur),
        }
    }
    out
}

// --- protected spans -------------------------------------------------------------------------

fn starts_with(chars: &[char], i: usize, what: &str) -> bool {
    let what: Vec<char> = what.chars().collect();
    chars.len() >= i + what.len() && chars[i..i + what.len()] == what[..]
}

fn find(chars: &[char], from: usize, what: &str) -> Option<usize> {
    (from..chars.len()).find(|&i| starts_with(chars, i, what))
}

/// The end of the span to protect that starts at `i`: fenced code, inline code, a pasted
/// image, a link, a file chip.
fn protected_end(s: &[char], i: usize) -> Option<usize> {
    let n = s.len();
    if starts_with(s, i, "```") {
        return find(s, i + 3, "```").map(|j| j + 3);
    }
    if s[i] == '`' {
        let mut j = i + 1;
        while j < n && s[j] != '`' && s[j] != '\n' {
            j += 1;
        }
        return (j < n && s[j] == '`' && j > i + 1).then_some(j + 1);
    }
    if starts_with(s, i, "[Image") {
        let mut j = i;
        while j < n && s[j] != ']' && s[j] != '\n' {
            j += 1;
        }
        return (j < n && s[j] == ']').then_some(j + 1);
    }
    if starts_with(s, i, "http://") || starts_with(s, i, "https://") {
        let mut j = i;
        while j < n && !s[j].is_whitespace() {
            j += 1;
        }
        while j > i && matches!(s[j - 1], '.' | ',' | ';' | ':' | '!' | '?' | ')') {
            j -= 1;
        }
        return Some(j);
    }
    if s[i] == '@' && (i == 0 || !(s[i - 1].is_alphanumeric() || matches!(s[i - 1], '_' | '.'))) {
        let mut j = i + 1;
        while j < n && (s[j].is_alphanumeric() || matches!(s[j], '.' | '_' | '/' | '\\' | '-')) {
            j += 1;
        }
        while j > i + 1 && matches!(s[j - 1], '.' | '-') {
            j -= 1;
        }
        return (j > i + 1).then_some(j);
    }
    None
}

fn marker(n: usize) -> String {
    format!("{OPEN}{n}{CLOSE}")
}

/// `text` with each code span, pasted image, link and file chip behind a marker, and the
/// spans: the model never sees them, so it cannot change them.
pub fn protect(text: &str) -> (String, Vec<String>) {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut items, mut i) = (String::new(), Vec::new(), 0);
    while i < chars.len() {
        let end = matches!(chars[i], '`' | '[' | 'h' | '@')
            .then(|| protected_end(&chars, i))
            .flatten();
        match end {
            Some(end) => {
                items.push(text_of(&chars, (i, end)));
                out.push_str(&marker(items.len()));
                i = end;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    (out, items)
}

/// The numbers of the markers in `text`, in the order they come.
fn markers(text: &str) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while let Some(open) = (i..chars.len()).find(|&k| chars[k] == OPEN) {
        let Some(close) = marker_end(&chars, open) else {
            break;
        };
        let inside: String = chars[open + 1..close].iter().collect();
        if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = inside.parse() {
                out.push(n);
            }
        }
        i = close + 1;
    }
    out
}

fn sorted(mut v: Vec<usize>) -> Vec<usize> {
    v.sort_unstable();
    v
}

/// `text` with its spans back; `None` when a marker is missing, repeated or unknown.
pub fn restore(text: &str, items: &[String]) -> Option<String> {
    if sorted(markers(text)) != (1..=items.len()).collect::<Vec<_>>() {
        return None;
    }
    let mut text = text.to_string();
    for k in (1..=items.len()).rev() {
        text = text.replace(&marker(k), &items[k - 1]);
    }
    Some(text)
}

/// Puts each term the owner taught behind a marker where one of the ways it is heard was
/// said: whole words, any case, the longest heard form first. Behind a marker the model
/// cannot "correct" it back ("Wispr Flow" into "Whisper Flow", as it did in the benchmark).
pub fn protect_heard(
    text: &str,
    items: &mut Vec<String>,
    heard: &[(String, Vec<String>)],
) -> String {
    let mut pairs: Vec<(&str, &str)> = heard
        .iter()
        .flat_map(|(term, forms)| forms.iter().map(move |form| (form.as_str(), term.as_str())))
        .collect();
    pairs.sort_by(|a, b| {
        b.0.chars()
            .count()
            .cmp(&a.0.chars().count())
            .then(a.0.cmp(b.0))
    });
    let mut text: Vec<char> = text.chars().collect();
    for (form, term) in pairs {
        let form: Vec<char> = fold(form).chars().collect();
        if form.is_empty() {
            continue;
        }
        let mut i = 0;
        loop {
            let low: Vec<char> = text.iter().flat_map(|&c| fold_char(c)).collect();
            if low.len() != text.len() {
                break; // a letter whose lowercase is two: positions no longer match
            }
            let Some(at) = (i..low.len().saturating_sub(form.len() - 1))
                .find(|&k| low[k..k + form.len()] == form[..])
            else {
                break;
            };
            let end = at + form.len();
            let edge = |c: char| c.is_alphanumeric() || c == OPEN || c == CLOSE;
            if (at > 0 && edge(low[at - 1])) || (end < low.len() && edge(low[end])) {
                i = at + 1;
                continue;
            }
            items.push(term.to_string());
            let mark: Vec<char> = marker(items.len()).chars().collect();
            i = at + mark.len();
            text.splice(at..end, mark);
        }
    }
    text.into_iter().collect()
}

/// The owner's terms apart from how they are heard: `Wispr Flow=whisper flow|wisper flow`
/// teaches that the name is heard as either form; a term without `=` is only a name.
pub fn split_pool(pool: &[String]) -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let (mut terms, mut heard) = (Vec::new(), Vec::new());
    for entry in pool {
        match entry.split_once('=') {
            Some((term, forms)) if !term.trim().is_empty() => {
                let forms: Vec<String> = forms
                    .split('|')
                    .map(str::trim)
                    .filter(|f| !f.is_empty())
                    .map(str::to_string)
                    .collect();
                terms.push(term.trim().to_string());
                if !forms.is_empty() {
                    heard.push((term.trim().to_string(), forms));
                }
            }
            _ => terms.push(entry.clone()),
        }
    }
    (terms, heard)
}

// --- language --------------------------------------------------------------------------------

const ES: &str = "el la los las de del que y en un una es no por para con se lo me mi como pero si ya cuando porque esto eso este esta hay muy más qué cómo también solo al quiero tiene";
const EN: &str = "the of and to in is it that this for with on you not be are was but if when what why how do does don't i my we should can will just have has from so";

/// English when more of the text's words are English function words than Spanish ones.
pub fn lang_of(text: &str) -> Lang {
    let (mut es, mut en) = (0, 0);
    let mut cur = String::new();
    for c in text.to_lowercase().chars().chain(std::iter::once(' ')) {
        if c.is_alphabetic() || c == '\'' {
            cur.push(c);
        } else if !cur.is_empty() {
            es += usize::from(ES.split(' ').any(|w| w == cur));
            en += usize::from(EN.split(' ').any(|w| w == cur));
            cur.clear();
        }
    }
    if en > es {
        Lang::En
    } else {
        Lang::Es
    }
}

// --- the sound of a word, and the candidates by sound ----------------------------------------

/// A rough sound of `s`, the same for a Spanish and an English spelling of one name:
/// "doquer" and "Docker", "llamol" and "YAML" as it is said.
pub fn key(s: &str) -> String {
    let mut s: String = fold(s)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    for (a, b) in [
        ("ph", "f"),
        ("ck", "k"),
        ("qu", "k"),
        ("gue", "ge"),
        ("gui", "gi"),
        ("sh", "ch"),
        ("th", "t"),
        ("ll", "i"),
        ("oo", "u"),
        ("ee", "i"),
    ] {
        s = s.replace(a, b);
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        match c {
            'c' if matches!(chars.get(i + 1), Some('e' | 'i')) => out.push('s'),
            'c' | 'q' => out.push('k'),
            'z' => out.push('s'),
            'v' => out.push('b'),
            'w' => out.push('u'),
            'y' => out.push('i'),
            'j' | 'h' => out.push('g'),
            'x' => out.push_str("ks"),
            other => out.push(other),
        }
    }
    let out = out.replace("kg", "ch");
    let mut last = None;
    out.chars()
        .filter(|&c| {
            let keep = last != Some(c);
            last = Some(c);
            keep
        })
        .collect()
}

/// A name and the ways it is heard.
pub type Entry = (String, Vec<String>);

/// The technology names the recogniser mishears, with how they sound (`lexicon.txt`).
pub fn lexicon() -> &'static [Entry] {
    static LEXICON: std::sync::OnceLock<Vec<Entry>> = std::sync::OnceLock::new();
    LEXICON.get_or_init(|| parse_lexicon(include_str!("lexicon.txt")))
}

fn parse_lexicon(text: &str) -> Vec<Entry> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (term, heard) = line.split_once('|').unwrap_or((line, ""));
            let heard = heard
                .split(',')
                .map(str::trim)
                .filter(|h| !h.is_empty())
                .map(str::to_string)
                .collect();
            (term.trim().to_string(), heard)
        })
        .collect()
}

/// The sounds a term is compared by: its own, its own without its extension, those of the
/// ways it is heard.
fn forms_of(term: &str, heard: &[String]) -> Vec<String> {
    let mut forms: Vec<&str> = std::iter::once(term)
        .chain(heard.iter().map(String::as_str))
        .collect();
    if term.trim_matches('.').contains('.') {
        if let Some(dot) = term.rfind('.') {
            forms.push(&term[..dot]);
        }
    }
    let mut out: Vec<String> = Vec::new();
    for form in forms {
        let k = key(form);
        if !k.is_empty() && !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// The words of `text` as said: split at whitespace, without the punctuation around each.
fn raw_words(text: &str) -> Vec<String> {
    strip_markers(text)
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The terms of `entries` that sound like one to three adjacent words of `text`: best
/// first, ties in the order given, at most `most`. A name of five sounds or fewer is not
/// guessed at ("rail" is not Rails): one of its forms must be what was said, by sound when
/// it has four or five, letter by letter when it has fewer ("si" is not CI).
pub fn pick_by_sound(entries: &[Entry], text: &str, most: usize) -> Vec<String> {
    use std::collections::HashSet;
    let raw = raw_words(text);
    let (mut windows, mut plain): (HashSet<String>, HashSet<String>) = Default::default();
    for n in 1..=SPAN {
        for window in raw.windows(n) {
            let joined = window.concat();
            let k = key(&joined);
            if !k.is_empty() {
                windows.insert(k);
            }
            plain.insert(fold(&joined));
        }
    }
    let windows_chars: Vec<Vec<char>> = windows.iter().map(|w| w.chars().collect()).collect();
    let mut scored: Vec<(f64, usize)> = Vec::new();
    for (i, (term, heard)) in entries.iter().enumerate() {
        let mut best: f64 = 0.0;
        for form in forms_of(term, heard) {
            let len = form.chars().count();
            if len < 4 {
                let spelled = std::iter::once(term).chain(heard.iter()).any(|x| {
                    let x: String = x.split_whitespace().collect();
                    key(&x).chars().count() < 4 && plain.contains(&fold(&x))
                });
                if spelled {
                    best = 1.0;
                }
            } else if len <= 5 {
                if windows.contains(&form) {
                    best = 1.0;
                }
            } else {
                let form: Vec<char> = form.chars().collect();
                for w in &windows_chars {
                    let longest = w.len().max(form.len());
                    if w.len().abs_diff(form.len()) as f64 / longest as f64 <= 1.0 - SOUND_MIN {
                        best = best.max(alike_chars(&form, w));
                    }
                }
            }
        }
        if best >= SOUND_MIN {
            scored.push((best, i));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(most)
        .map(|(_, i)| entries[i].0.clone())
        .collect()
}

/// The terms shown to the model for `text`: the project's by sound, then the technology
/// names; for typed text only the project's, since nobody misheard anything.
pub fn candidates(pool: &[String], text: &str, typed: bool) -> Vec<String> {
    let entries: Vec<Entry> = pool.iter().map(|t| (t.clone(), Vec::new())).collect();
    let mut terms = pick_by_sound(&entries, text, MAX_TERMS);
    if !typed {
        for term in pick_by_sound(lexicon(), text, MAX_TERMS) {
            if !terms.contains(&term) {
                terms.push(term);
            }
        }
        terms.truncate(MAX_TERMS);
    }
    terms
}

/// How alike two spans sound: by their sounds or by their letters, the closer.
fn sounds_like(a: &str, b: &str) -> f64 {
    let plain = |s: &str| -> String { fold(s).chars().filter(|c| c.is_alphanumeric()).collect() };
    let mut best: f64 = 0.0;
    for (x, y) in [(key(a), key(b)), (plain(a), plain(b))] {
        if !x.is_empty() && !y.is_empty() {
            best = best.max(alike(&x, &y));
        }
    }
    best
}

// --- the guards on one answer ----------------------------------------------------------------

/// The share of the answer's words of four letters or more that are close to a word of the
/// input, or part of one; 1 when it has none.
pub fn support(input: &str, output: &str) -> f64 {
    let said: Vec<Vec<char>> = words(input).iter().map(|w| w.chars().collect()).collect();
    let written: Vec<Vec<char>> = words(output)
        .iter()
        .map(|w| w.chars().collect::<Vec<_>>())
        .filter(|w| w.len() >= 4)
        .collect();
    if written.is_empty() {
        return 1.0;
    }
    let near = |w: &Vec<char>| {
        said.iter().any(|s| {
            alike_chars(w, s) >= SAME_WORD || s.windows(w.len()).any(|part| part == w.as_slice())
        })
    };
    written.iter().filter(|w| near(w)).count() as f64 / written.len() as f64
}

/// Removes the bold markers the prompt forbids and the spaces at the ends of each line.
pub fn tidy(s: &str) -> String {
    s.replace("**", "")
        .split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

const NUMBER_WORDS: &str = "cero uno una dos tres cuatro cinco seis siete ocho nueve diez once doce trece catorce quince veinte treinta cuarenta cincuenta sesenta setenta ochenta noventa cien ciento quinientos mil millon millones medio punto one two three four five six seven eight nine ten eleven twelve twenty thirty forty fifty sixty seventy eighty ninety hundred thousand million half point dot";

/// Whether `w` says a number, or is part of saying one ("punto", "mil").
fn is_number_word(w: &str) -> bool {
    let w = fold(w);
    NUMBER_WORDS.split(' ').any(|n| n == w)
        || w.starts_with("veinti")
        || w.ends_with("cientos")
        || (w.ends_with("teen") && w.chars().count() > 4)
}

/// The numbers of `s` as written: digits, with `.`, `,` or `:` between digits.
fn numbers(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let (mut out, mut i, n) = (Vec::new(), 0, chars.len());
    while i < n {
        if chars[i].is_numeric() {
            let mut j = i + 1;
            while j < n
                && (chars[j].is_numeric()
                    || (matches!(chars[j], '.' | ',' | ':')
                        && j + 1 < n
                        && chars[j + 1].is_numeric()))
            {
                j += 1;
            }
            out.push(text_of(&chars, (i, j)));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// The numbers in `output` that `input` does not have, of two digits or more: figures the
/// model made up. None when `input` says a number in words, which the model may have
/// written in digits.
pub fn new_numbers(input: &str, output: &str) -> Vec<String> {
    if words(input).iter().any(|w| is_number_word(w)) {
        return Vec::new();
    }
    let said = numbers(input);
    let small =
        |x: &str| x.chars().count() <= 2 && x.chars().all(char::is_numeric) && !x.starts_with('0');
    numbers(output)
        .into_iter()
        .filter(|x| !said.contains(x) && !small(x))
        .collect()
}

/// Accepts the model's `output` for `input`, tidied, or says why it is not the same message:
/// empty, an echo of the prompt, code the owner did not say, much longer or much shorter,
/// made of words the owner did not say (an answer, a translation), in another language,
/// with a number of its own, or without the markers it was given.
pub fn accept(input: &str, output: &str, tier: Tier, lang: Lang) -> Result<String, &'static str> {
    let output = tidy(output);
    let (len_in, len_out) = (input.chars().count() as f64, output.chars().count() as f64);
    let (low, high) = tier.bounds();
    if output.is_empty() {
        Err("empty")
    } else if output.contains("<dictado>") || output.contains("Candidatos") {
        Err("echo")
    } else if output.contains("```") && !input.contains("```") {
        Err("code")
    } else if len_out > len_in * high + SLACK as f64 {
        Err("long")
    } else if len_out < len_in * low {
        Err("short")
    } else if support(input, &output) < SUPPORT_MIN {
        Err("support")
    } else if len_in >= 20.0 && lang_of(&output) != lang {
        Err("language")
    } else if !new_numbers(input, &output).is_empty() {
        Err("number")
    } else if sorted(markers(&output)) != sorted(markers(input)) {
        Err("markers")
    } else {
        Ok(output)
    }
}

// --- a constraint the answer lost ------------------------------------------------------------

/// What says that a clause takes something back: the clause and those around it may vanish.
const RETRACT: &str = "mejor no|olvida|olvidalo|olvidate|perdon|no espera|espera no|ah espera|ah no|quise decir|mejor dicho|o mas bien|me equivoque|corrijo|digo|pense|habia pensado|primera idea|al principio|pensandolo bien|pero no|bueno no|no mejor|quitalo|scratch that|never mind|nevermind|no wait|wait no|wait actually|actually no|but no|i mean|or rather|make that|my first thought|at first|first i wanted|forget it|forget that";
/// What makes a clause a constraint or a condition: losing one is what costs an agent most.
const CONSTRAINT: &str = "no|nunca|ni|sin|solo|tampoco|nada|ningun|ninguna|maximo|minimo|debe|deben|tiene que|tienen que|antes de|siempre|importante|ojo|salvo|excepto|don't|do not|doesn't|never|without|only|must|should|shouldn't|not|keep|before|always|except|unless|at most|at least";
const STOP: &str = "para como pero porque cuando donde entonces tambien esto esta este esos esas tiene tienen quiero quiere seria bueno pues algo todo toda todos todas cosa cosas creo solo cada otra otro mismo misma hacer hace haga sobre desde hasta that this with from have what when then they them there their just like want would should could about into also";
const NEGATORS: [&str; 6] = ["no", "don't", "nunca", "never", "sin", "solo"];
const JOINERS: [&str; 4] = ["y", "and", "pero", "but"];

/// Lowercase words without accents, an apostrophe kept inside: for matching phrases.
fn plain_tokens(s: &str) -> Vec<String> {
    let (mut out, mut cur) = (Vec::new(), String::new());
    for c in fold(s).chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || (matches!(c, '\'' | '’') && !cur.is_empty()) {
            cur.push(if c == '’' { '\'' } else { c });
        } else if !cur.is_empty() {
            out.push(cur.trim_end_matches('\'').to_string());
            cur.clear();
        }
    }
    out
}

/// Whether one of the phrases of `table` (separated by `|`) is in `tokens`, word by word.
fn has_phrase(tokens: &[String], table: &str) -> bool {
    table.split('|').any(|phrase| {
        let phrase: Vec<&str> = phrase.split(' ').collect();
        tokens
            .windows(phrase.len())
            .any(|w| w.iter().map(String::as_str).eq(phrase.iter().copied()))
    })
}

/// `sentence` cut at each comma before whitespace.
fn split_commas(sentence: &str) -> Vec<String> {
    let chars: Vec<char> = sentence.chars().collect();
    let (mut out, mut start, mut i) = (Vec::new(), 0, 0);
    while i < chars.len() {
        if chars[i] == ',' && chars.get(i + 1).is_some_and(|c| c.is_whitespace()) {
            out.push(text_of(&chars, (start, i)));
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            start = j;
            i = j;
            continue;
        }
        i += 1;
    }
    out.push(text_of(&chars, (start, chars.len())));
    out.into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// The clauses of `text` with the index of each one's sentence: sentences end at `.`, `!`,
/// `?`, `;` or `:` before whitespace, or at a line break; clauses at a comma, and before
/// "y", "and", "pero" or "but" when a negation follows (after an optional "que").
fn clauses(text: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let (mut sents, mut start, mut i) = (Vec::new(), 0, 0);
    while i < chars.len() {
        let c = chars[i];
        let stop = matches!(c, '.' | '!' | '?' | ';' | ':')
            && chars.get(i + 1).is_some_and(|c| c.is_whitespace());
        if c == '\n' || stop {
            sents.push(text_of(&chars, (start, i + usize::from(c != '\n'))));
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            start = j;
            i = j;
            continue;
        }
        i += 1;
    }
    sents.push(text_of(&chars, (start.min(chars.len()), chars.len())));
    let mut out = Vec::new();
    for (si, sentence) in sents.iter().filter(|s| !s.trim().is_empty()).enumerate() {
        for part in split_commas(sentence) {
            let ws: Vec<&str> = part.split_whitespace().collect();
            let mut cur: Vec<&str> = Vec::new();
            for (k, word) in ws.iter().enumerate() {
                let next: Vec<String> = ws[k + 1..(k + 3).min(ws.len())]
                    .iter()
                    .map(|x| {
                        fold(x)
                            .trim_matches(|c| matches!(c, ',' | '.' | ';' | ':'))
                            .to_string()
                    })
                    .collect();
                let negates = |w: &String| NEGATORS.contains(&w.as_str());
                let follows = next.first().is_some_and(|first| {
                    negates(first) || (first == "que" && next.get(1).is_some_and(negates))
                });
                if JOINERS.contains(&fold(word).as_str()) && !cur.is_empty() && follows {
                    out.push((si, cur.join(" ")));
                    cur.clear();
                } else {
                    cur.push(word);
                }
            }
            if !cur.is_empty() {
                out.push((si, cur.join(" ")));
            }
        }
    }
    out
}

/// The words of `s` that carry what it says: four letters or more, not a common word.
fn content(s: &str) -> Vec<String> {
    words(s)
        .into_iter()
        .filter(|w| w.chars().count() >= 4 && !STOP.split(' ').any(|stop| stop == fold(w)))
        .collect()
}

/// Whether `w` is, or nearly is, one of `bag`.
fn near<'a>(w: &str, bag: impl IntoIterator<Item = &'a String>) -> bool {
    let (wl, wc) = (w.chars().count(), w.chars().collect::<Vec<_>>());
    bag.into_iter().any(|b| {
        let bl = b.chars().count();
        w == b
            || (wl.abs_diff(bl) <= 3 && alike_chars(&wc, &b.chars().collect::<Vec<_>>()) >= 0.7)
            || (bl >= 5 && w.contains(b.as_str()))
            || (wl >= 5 && b.contains(w))
    })
}

/// The constraint clauses of `input` none of whose own words reached `output`, leaving
/// out what the person took back. A clause's own words are those said in no other clause.
/// A constraint dropped is the costliest loss, and nothing in the answer shows it: the
/// model is asked again with what is missing.
pub fn lost_constraints(input: &str, output: &str) -> Vec<String> {
    let cls = clauses(input);
    let written: Vec<String> = words(output);
    let own_words: Vec<Vec<String>> = cls.iter().map(|(_, c)| content(c)).collect();
    let mut lost = Vec::new();
    for (i, (si, clause)) in cls.iter().enumerate() {
        if !has_phrase(&plain_tokens(clause), CONSTRAINT) {
            continue;
        }
        let around: Vec<&str> = cls
            .iter()
            .enumerate()
            .filter(|(j, (sj, _))| sj == si || (i <= *j && *j <= i + 2))
            .map(|(_, (_, c))| c.as_str())
            .collect();
        if has_phrase(&plain_tokens(&around.join(" ")), RETRACT) {
            continue;
        }
        let others: Vec<&String> = own_words
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .flat_map(|(_, ws)| ws)
            .collect();
        let own: Vec<&String> = own_words[i]
            .iter()
            .filter(|w| !near(w, others.iter().copied()))
            .collect();
        if !own.is_empty() && !own.iter().any(|w| near(w, &written)) {
            lost.push(clause.clone());
        }
    }
    lost
}

// --- a substitution that does not sound like what was said -----------------------------------

const FILLER: &str = "eh este pues bueno o sea a ver digamos um uh like you know so well mmm ah oye mira entonces y que la el lo de en es un una al del se me te le por para con no si ya the an and of to in is it";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Equal,
    Replace,
    Delete,
    Insert,
}

/// The edit script from `a` to `b` by longest common subsequence, as (op, i1, i2, j1, j2);
/// of equally long subsequences, the one that matches earliest.
fn diff(a: &[String], b: &[String]) -> Vec<(Op, usize, usize, usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * width + j] = if a[i] == b[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut ops: Vec<(Op, usize, usize, usize, usize)> = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    let flush = |ops: &mut Vec<_>, open: &mut Option<(usize, usize)>, i: usize, j: usize| {
        if let Some((di, dj)) = open.take() {
            let op = if i > di && j > dj {
                Op::Replace
            } else if i > di {
                Op::Delete
            } else {
                Op::Insert
            };
            ops.push((op, di, i, dj, j));
        }
    };
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            flush(&mut ops, &mut open, i, j);
            match ops.last_mut() {
                Some(last) if last.0 == Op::Equal => {
                    last.2 = i + 1;
                    last.4 = j + 1;
                }
                _ => ops.push((Op::Equal, i, i + 1, j, j + 1)),
            }
            i += 1;
            j += 1;
        } else {
            open.get_or_insert((i, j));
            if table[(i + 1) * width + j] >= table[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    if i < n || j < m {
        open.get_or_insert((i, j));
    }
    flush(&mut ops, &mut open, n, m);
    ops
}

/// `output` with each substitution undone that puts, in place of one to three words the
/// person said, words the person did not say and that do not sound like them, and the
/// (said, written) pairs undone. A word heard wrong and put right sounds like what was
/// heard; "pisa" turned into "es igual" does not, and changes what the person meant.
pub fn veto(input: &str, output: &str, terms: &[String]) -> (String, Vec<(String, String)>) {
    let (inp, out): (Vec<char>, Vec<char>) = (input.chars().collect(), output.chars().collect());
    let (ta, tb) = (tokens(&inp), tokens(&out));
    let wa: Vec<String> = ta.iter().map(|&t| fold(&text_of(&inp, t))).collect();
    let wb: Vec<String> = tb.iter().map(|&t| fold(&text_of(&out, t))).collect();
    let squash = |s: &str| -> String { fold(s).chars().filter(|c| c.is_alphanumeric()).collect() };
    let mut cands: Vec<String> = terms.iter().map(|t| fold(t)).collect();
    for term in terms {
        let chars: Vec<char> = term.chars().collect();
        cands.extend(
            tokens(&chars)
                .into_iter()
                .map(|t| fold(&text_of(&chars, t))),
        );
    }
    let squashed: Vec<String> = terms.iter().map(|t| squash(t)).collect();
    let unsaid = |w: &String| {
        let len = w.chars().count();
        if len < 3
            || wa.contains(w)
            || cands.contains(w)
            || w.starts_with(OPEN)
            || w.chars().any(char::is_numeric)
        {
            return false;
        }
        let wc: Vec<char> = w.chars().collect();
        !wa.iter().any(|s| {
            s.chars().count() >= 4
                && len >= 4
                && alike_chars(&wc, &s.chars().collect::<Vec<_>>()) >= 0.7
        })
    };
    let (mut undone, mut text, mut last) = (Vec::new(), String::new(), 0);
    for (op, i1, i2, j1, j2) in diff(&wa, &wb) {
        if op != Op::Replace || i2 - i1 > VETO_SPAN || j2 - j1 > VETO_SPAN {
            continue;
        }
        let old = text_of(&inp, (ta[i1].0, ta[i2 - 1].1));
        let new = text_of(&out, (tb[j1].0, tb[j2 - 1].1));
        let substance = wa[i1..i2]
            .iter()
            .any(|w| w.chars().count() >= 4 && !FILLER.split(' ').any(|f| f == w));
        let number = old.chars().chain(new.chars()).any(char::is_numeric)
            || wa[i1..i2].iter().any(|w| is_number_word(w));
        if !substance
            || number
            || !wb[j1..j2].iter().any(unsaid)
            || squashed.contains(&squash(&new))
            || sounds_like(&old, &new) >= VETO_SOUND
        {
            continue;
        }
        // The capital the sentence gave the first word stays.
        let capital = new.chars().next().is_some_and(char::is_uppercase)
            && !old.chars().next().is_some_and(char::is_uppercase);
        let fixed: String = if capital {
            let mut chars = old.chars();
            chars
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(chars)
                .collect()
        } else {
            old.clone()
        };
        text.extend(&out[last..tb[j1].0]);
        text.push_str(&fixed);
        last = tb[j2 - 1].1;
        undone.push((old, new));
    }
    text.extend(&out[last..]);
    (text, undone)
}

// --- the whole of it -------------------------------------------------------------------------

/// Who speaks in a turn of the exchange with the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

/// One question to the model: the instructions, the turns so far and how much it may write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub system: String,
    pub turns: Vec<(Role, String)>,
    pub max_tokens: u32,
    /// How many bytes at the start of `system` every text of the same form shares: what the
    /// server is worth having read ahead of the text, and keeping.
    pub fixed: usize,
}

/// What became of a text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Improved {
    /// The text to use: improved, or as it was given where the model's answer was refused.
    pub text: String,
    /// The reason each refused piece was refused, as [`accept`] names it.
    pub refused: Vec<&'static str>,
    /// The substitutions undone, as (said, written).
    pub vetoed: Vec<(String, String)>,
    /// Whether a second answer put back a constraint the first one lost.
    pub repaired: bool,
    /// How many times the model was asked.
    pub asked: usize,
    /// How many pieces the text was improved in.
    pub pieces: usize,
}

/// One piece through the model and its checks: the accepted text, `Ok(None)` when the piece
/// stands as it was said, `Err` when the model could not be asked.
fn improve_piece<E>(
    piece: &str,
    tier: Tier,
    pool: &[String],
    typed: bool,
    format: bool,
    ask: &mut dyn FnMut(&Ask) -> Result<String, E>,
    done: &mut Improved,
) -> Result<Option<String>, E> {
    let terms = candidates(pool, piece, typed);
    let lang = lang_of(piece);
    let mut question = Ask {
        system: polish::system_prompt(tier, &terms, typed, format, lang),
        turns: vec![(Role::User, polish::user_message(piece))],
        max_tokens: polish::max_tokens(piece),
        fixed: polish::system_fixed(tier, typed, format).len(),
    };
    let raw = ask(&question)?;
    done.asked += 1;
    let mut accepted = accept(piece, &raw, tier, lang);
    if let (Ok(out), Tier::Medium | Tier::Long) = (&accepted, tier) {
        let lost = lost_constraints(piece, out);
        if !lost.is_empty() {
            question.turns.push((Role::Assistant, raw));
            question
                .turns
                .push((Role::User, polish::repair_message(&lost)));
            let again = ask(&question)?;
            done.asked += 1;
            if let Ok(second) = accept(piece, &again, tier, lang) {
                if lost_constraints(piece, &second).len() < lost.len() {
                    accepted = Ok(second);
                    done.repaired = true;
                }
            }
        }
    }
    match accepted {
        Ok(out) => {
            let (out, undone) = veto(piece, &out, &terms);
            done.vetoed.extend(undone);
            Ok(Some(out))
        }
        Err(reason) => {
            done.refused.push(reason);
            Ok(None)
        }
    }
}

/// Improves `text` with the model behind `ask`: its protected spans kept as they are, the
/// owner's `heard` forms replaced, and each piece tidied in the form its length calls for,
/// with the terms of `pool` that sound like what was said. `typed` is a text written by
/// hand: nobody misheard it. `format` allows lists and paragraphs. Wherever the model's answer is refused, that piece stands as it
/// was given. `Err` is the first failure to ask the model: then nothing was improved.
pub fn improve<E>(
    text: &str,
    pool: &[String],
    heard: &[(String, Vec<String>)],
    typed: bool,
    format: bool,
    ask: &mut dyn FnMut(&Ask) -> Result<String, E>,
) -> Result<Improved, E> {
    let (masked, mut items) = protect(text);
    let masked = protect_heard(&masked, &mut items, heard);
    let tier = tier_of(&masked);
    let mut done = Improved::default();
    if tier == Tier::Skip {
        done.text = restore(&masked, &items).unwrap_or_else(|| text.to_string());
        return Ok(done);
    }
    let mut parts = Vec::new();
    for piece in pieces(&masked) {
        done.pieces += 1;
        let improved = improve_piece(&piece, tier, pool, typed, format, ask, &mut done)?;
        parts.push(improved.unwrap_or(piece));
    }
    done.text = restore(&parts.join("\n\n"), &items).unwrap_or_else(|| text.to_string());
    Ok(done)
}
