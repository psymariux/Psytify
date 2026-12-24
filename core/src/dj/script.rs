//! The DJ's words: short, warm Italian radio speech written for a neural voice.
//!
//! The text is the one thing of the DJ's voice that the client controls (the server picks the voice and
//! its prosody), so it is written for the ear: short sentences, a comma where a host would breathe, no
//! quotes, brackets or symbols that a voice reads badly, no statistics. Every piece (greeting, opener,
//! mood, track line, closer) has several variants chosen by the set's seed, so two sets never sound the
//! same; the first set introduces the DJ, the later ones only link to the music.

use super::{DjVibe, DjVoice};
use crate::api::Track;
use crate::api::dj::MAX_DJ_SCRIPT_CHARS;

/// The length the script aims at, in characters: about 15 seconds of speech. Optional sentences are dropped
/// until the text fits.
pub const TARGET_SCRIPT_CHARS: usize = 260;
/// Longest name of a track or an artist said aloud: beyond it the name is cut at a word.
const MAX_NAME_CHARS: usize = 44;
/// Longest first name used to address the listener.
const MAX_LISTENER_CHARS: usize = 18;

/// Inputs used to craft a natural Italian DJ commentary script.
pub struct DjScriptContext<'a> {
    pub display_name: Option<&'a str>,
    pub hour: u8,
    pub vibe: DjVibe,
    pub voice: DjVoice,
    /// 1 for the first set of a session, then 2, 3...
    pub set_number: u32,
    /// The listener's most played artist and the plays: only the artist is said, never the count.
    pub top_artist: Option<(&'a str, u32)>,
    pub tracks: &'a [Track],
    /// Picks the variants: the same seed gives the same script.
    pub seed: u64,
    /// What the listener asked for, when this set answers a request: it is said instead of the mood.
    pub request: Option<&'a str>,
}

/// A sentence and how soon it goes when the script is too long (0: never).
struct Part {
    text: String,
    droppable: u8,
}

impl Part {
    fn keep(text: impl Into<String>) -> Self {
        Self { text: text.into(), droppable: 0 }
    }

    fn optional(text: impl Into<String>, droppable: u8) -> Self {
        Self { text: text.into(), droppable }
    }
}

/// Generates the Italian DJ script (`<= MAX_DJ_SCRIPT_CHARS`, normally 150 to 260 characters) for
/// `POST /v1/dj/speak`.
pub fn generate_dj_script(ctx: &DjScriptContext<'_>) -> String {
    let who = listener(ctx.display_name);
    let who = who.as_deref();
    let first = ctx.set_number <= 1;
    let mut pick = Picker::new(ctx.seed);
    // A track whose title or artist is nothing a voice can say is skipped: the line is about the next one.
    let named: Vec<(String, String)> = ctx
        .tracks
        .iter()
        .map(|t| (speakable(&t.title), speakable(&t.artist.name)))
        .filter(|(title, artist)| !title.is_empty() && !artist.is_empty())
        .take(2)
        .collect();

    let mut parts: Vec<Part> = Vec::new();
    if first {
        parts.push(Part::keep(greeting(ctx.hour, who, &mut pick)));
        parts.push(Part::optional(introduction(ctx.voice, &mut pick), 3));
        if let Some((artist, plays)) = ctx.top_artist
            && plays > 0
        {
            let artist = speakable(artist);
            if !artist.is_empty() && pick.chance(2) {
                parts.push(Part::optional(taste_line(&artist, &mut pick), 4));
            }
        }
    } else {
        parts.push(Part::keep(transition(who, &mut pick)));
    }
    match ctx.request.map(speakable).filter(|asked| !asked.is_empty()) {
        Some(asked) => parts.push(Part::keep(request_line(&asked, &mut pick))),
        None => parts.push(Part::optional(mood_line(ctx.vibe, first, &mut pick), 2)),
    }
    if let Some((title, artist)) = named.first() {
        parts.push(Part::keep(opening_track_line(title, artist, first, &mut pick)));
    }
    if let Some((title, artist)) = named.get(1) {
        parts.push(Part::optional(next_track_line(title, artist, &mut pick), 5));
    }
    parts.push(Part::optional(closer(ctx.voice, first, &mut pick), 1));

    fit(parts)
}

/// Joins the parts, dropping the most expendable ones until the text fits the target, then guarantees
/// the hard limit.
fn fit(mut parts: Vec<Part>) -> String {
    loop {
        let text = join(&parts);
        if text.chars().count() <= TARGET_SCRIPT_CHARS {
            return text;
        }
        let Some(ix) = parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.droppable > 0)
            .max_by_key(|(_, p)| p.droppable)
            .map(|(ix, _)| ix)
        else {
            return clip_at_sentence(&text, MAX_DJ_SCRIPT_CHARS);
        };
        parts.remove(ix);
    }
}

fn join(parts: &[Part]) -> String {
    parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// At most `max` characters, ending on a full sentence if there is one in the second half, else on a word.
fn clip_at_sentence(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let clipped: String = text.chars().take(max).collect();
    let end = clipped
        .rfind(['.', '!', '?'])
        .filter(|ix| *ix >= clipped.len() / 2)
        .map(|ix| ix + 1)
        .or_else(|| clipped.rfind(' '))
        .unwrap_or(clipped.len());
    let mut out = clipped[..end].trim_end_matches([' ', ',', ';', ':', '-']).to_owned();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

// ---------- The pieces ----------

fn greeting(hour: u8, who: Option<&str>, pick: &mut Picker) -> String {
    // `{n}` is the name with its comma or space, or nothing.
    let options: &[&str] = match hour {
        5..=11 => &[
            "Buongiorno{,n}.",
            "Ehi{ n}, buongiorno.",
            "Buongiorno{,n}, si comincia bene.",
            "Ciao{ n}, buongiorno.",
        ],
        12..=17 => &[
            "Buon pomeriggio{,n}.",
            "Ciao{ n}, buon pomeriggio.",
            "Eccoci{,n}, la musica comincia adesso.",
            "Ehi{ n}, buon pomeriggio.",
        ],
        18..=21 => &[
            "Buonasera{,n}.",
            "Ciao{ n}, buonasera.",
            "Ehi{ n}, buonasera.",
            "Buonasera{,n}, mettiamoci comodi.",
        ],
        _ => &[
            "Ciao{ n}, a quest'ora la musica fa compagnia.",
            "Ehi{ n}, è notte, ma la musica è sveglia.",
            "Buonanotte{,n}, o quasi.",
            "Ciao{ n}, di notte si ascolta meglio.",
        ],
    };
    with_name(pick.of(options), who)
}

fn introduction(voice: DjVoice, pick: &mut Picker) -> String {
    let name = voice.label();
    pick.of(&[
        "Sono {v}, il tuo DJ su Psytify.",
        "Qui {v}, il tuo DJ.",
        "Sono {v}, per un po' la musica la scelgo io.",
        "Sono {v}, e questa è la tua radio.",
    ])
    .replace("{v}", name)
}

fn taste_line(artist: &str, pick: &mut Picker) -> String {
    pick.of(&[
        "So che ultimamente ascolti molto {a}.",
        "Lo so, {a} ti fa compagnia da un po'.",
        "Ho notato che {a} non ti stanca mai.",
        "{a} non può mancare, lo so.",
    ])
    .replace("{a}", artist)
}

fn transition(who: Option<&str>, pick: &mut Picker) -> String {
    let options: &[&str] = &[
        "Cambiamo aria{, n}.",
        "Eccoci di nuovo{, n}.",
        "E adesso un altro giro di musica{ per n}.",
        "Restiamo insieme{, n}.",
        "Ehi{ n}, non ti lascio, si va avanti.",
        "Cambio di scena{, n}.",
    ];
    with_name(pick.of(options), who)
}

fn request_line(asked: &str, pick: &mut Picker) -> String {
    pick.of(&[
        "Mi hai chiesto {r}, eccoti servito.",
        "Richiesta ricevuta, si va di {r}.",
        "Volevi {r}, ci penso io.",
        "Hai detto {r}, ottima idea.",
    ])
    .replace("{r}", asked)
}

fn mood_line(vibe: DjVibe, first: bool, pick: &mut Picker) -> String {
    let options: &[&str] = match (vibe, first) {
        (DjVibe::Energia, true) => &[
            "Oggi si parte con un po' di energia.",
            "Un po' di ritmo per cominciare col piede giusto.",
            "Si alzano un po' i giri.",
        ],
        (DjVibe::Energia, false) => {
            &["Questa volta più ritmo.", "Alziamo un po' i giri.", "Un po' di carica non fa male."]
        }
        (DjVibe::Notturno, true) => &[
            "Atmosfera morbida e notturna, senza fretta.",
            "Luci basse e suoni morbidi.",
            "Qualcosa di notturno, per andare piano.",
        ],
        (DjVibe::Notturno, false) => {
            &["Adesso suoni più morbidi.", "Abbassiamo le luci.", "Qualcosa di notturno, con calma."]
        }
        (DjVibe::Classici, true) => &[
            "Qualche vecchio amico, i brani di sempre.",
            "Si torna ai classici che conosci bene.",
            "Musica che sa di casa.",
        ],
        (DjVibe::Classici, false) => {
            &["Ancora qualche classico.", "Un po' di brani di sempre.", "Torniamo a casa, musicalmente."]
        }
        (DjVibe::Scoperta, true) => &[
            "Oggi un po' di scoperta, fuori dal solito giro.",
            "Qualcosa di nuovo da scoprire insieme.",
            "Usciamo un attimo dai soliti sentieri.",
        ],
        (DjVibe::Scoperta, false) => {
            &["Adesso qualcosa di nuovo.", "Un po' di scoperta.", "Cerchiamo qualcosa fuori dal solito."]
        }
        (DjVibe::Auto | DjVibe::Focus, true) => &[
            "Un ritmo costante, per restare concentrati.",
            "Musica che accompagna senza distrarre.",
            "Un sottofondo giusto per lavorare bene.",
        ],
        (DjVibe::Auto | DjVibe::Focus, false) => &[
            "Un ritmo costante, per restare sul pezzo.",
            "Musica che accompagna senza distrarre.",
            "Si va avanti, con calma.",
        ],
    };
    pick.of(options).to_owned()
}

fn opening_track_line(title: &str, artist: &str, first: bool, pick: &mut Picker) -> String {
    let options: &[&str] = if first {
        &[
            "Si parte con {t}, di {a}.",
            "Il primo brano è {t}, di {a}.",
            "Apriamo con {t}, di {a}.",
            "Ad aprire c'è {a}, con {t}.",
        ]
    } else {
        &[
            "Adesso {t}, di {a}.",
            "Si riparte con {t}, di {a}.",
            "Ora tocca a {a}, con {t}.",
            "Cominciamo con {t}, di {a}.",
        ]
    };
    pick.of(options).replace("{t}", title).replace("{a}", artist)
}

fn next_track_line(title: &str, artist: &str, pick: &mut Picker) -> String {
    pick.of(&[
        "Subito dopo, {t}, di {a}.",
        "Poi {t}, di {a}.",
        "Più tardi, {t}, di {a}.",
        "E dopo, {a}, con {t}.",
    ])
    .replace("{t}", title)
    .replace("{a}", artist)
}

/// The closing line, with a touch of the voice's character: Diego energetic, Isabella warm, Giuseppe calm.
fn closer(voice: DjVoice, first: bool, pick: &mut Picker) -> String {
    let common: &[&str] = if first {
        &["Buon ascolto.", "Allora, buon ascolto.", "Spero ti piaccia."]
    } else {
        &["Buon ascolto.", "Si continua.", "Ancora buon ascolto."]
    };
    let own: &[&str] = match voice {
        DjVoice::Diego => &["Si parte!", "Dai, che si comincia!", "Pronti, via!"],
        DjVoice::Isabella => &["Prenditi un attimo, ci sono io.", "Respira e ascolta.", "Resta con me."],
        DjVoice::Giuseppe => {
            &["Con calma, senza fretta.", "Prendiamoci il nostro tempo.", "Buon viaggio, allora."]
        }
    };
    // Two of the three picks are the voice's own: its character comes through more often than not.
    if pick.chance(3) { pick.of(common).to_owned() } else { pick.of(own).to_owned() }
}

// ---------- Names the voice can say ----------

/// The listener's first name, if it is one a voice can say.
fn listener(display_name: Option<&str>) -> Option<String> {
    let first = display_name?.split_whitespace().next()?;
    let ok = first.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-')
        && (2..=MAX_LISTENER_CHARS).contains(&first.chars().count());
    ok.then(|| first.to_owned())
}

/// Replaces the `{n}` family of markers with the name, with the punctuation the marker spells out, or drops
/// them if there is no name: `{,n}` becomes ` Marco` after a comma, `{ n}` a space and the name,
/// `{, n}` the same as `{,n}`, `{ per n}` ` per Marco`.
fn with_name(template: &str, who: Option<&str>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(len) = rest[start..].find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let marker = &rest[start + 1..start + len];
        if let Some(name) = who {
            let lead = marker.trim_end_matches('n');
            out.push_str(&match lead {
                "," | ", " => format!(", {name}"),
                " " => format!(" {name}"),
                other => format!("{other}{name}"),
            });
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out
}

/// A track or artist name as a voice should say it: no brackets, version tags or symbols, "and" for the
/// ampersand, SHOUTED words in plain case, and no longer than a breath.
pub fn speakable(name: &str) -> String {
    let mut text = String::with_capacity(name.len());
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            '&' | '+' => text.push_str(" e "),
            '$' => text.push('s'),
            '"' | '“' | '”' | '«' | '»' | '`' | '´' | '‘' => {}
            '’' => text.push('\''),
            '/' | '\\' | '|' | '_' | '*' | '#' | '@' | '~' | '^' | '=' | '<' | '>' | ':' | ';' | '…' => {
                text.push(' ');
            }
            '–' | '—' => text.push_str(" - "),
            c if c.is_alphanumeric() || matches!(c, ' ' | '\'' | '-' | ',' | '.' | '!' | '?') => text.push(c),
            _ => text.push(' '),
        }
    }
    let text = drop_version_suffix(&text);
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| w.trim_start_matches([',', '-']).trim_end_matches('-'))
        .filter(|w| !w.is_empty())
        .map(|w| if is_shouted(w) { title_case(w) } else { w.to_owned() })
        .collect();
    let mut out = words.join(" ");
    out = out.trim_matches(|c: char| matches!(c, '.' | ',' | '-' | ' ' | '!' | '?')).to_owned();
    cut_at_word(&out, MAX_NAME_CHARS)
}

/// "Song - Remastered 2011" and "Song - Live at Wembley" say only "Song"; another " - " is a pause.
fn drop_version_suffix(text: &str) -> String {
    const TAGS: [&str; 12] = [
        "remaster", "live", "version", "mix", "edit", "radio", "deluxe", "mono", "stereo", "feat", "bonus",
        "demo",
    ];
    match text.split_once(" - ") {
        Some((head, tail)) => {
            let lower = tail.to_lowercase();
            if TAGS.iter().any(|tag| lower.contains(tag)) {
                head.to_owned()
            } else {
                format!("{head}, {tail}")
            }
        }
        None => text.to_owned(),
    }
}

/// Four letters or more, all capitals: "WEEKND" would be spelled out by some voices, "AC" and "U2" are fine.
fn is_shouted(word: &str) -> bool {
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    letters >= 4 && word.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)
}

fn title_case(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
    })
}

fn cut_at_word(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let clipped: String = text.chars().take(max).collect();
    let end = clipped.rfind(' ').filter(|ix| *ix > max / 2).unwrap_or(clipped.len());
    clipped[..end].trim_end_matches([' ', ',', '-', '.', '!', '?']).to_owned()
}

// ---------- Choosing ----------

/// Deterministic choices from a seed (SplitMix64): the same seed always says the same thing.
struct Picker(u64);

impl Picker {
    fn new(seed: u64) -> Self {
        // Consecutive seeds must not give consecutive choices: the seed is scrambled first.
        let mut z = seed ^ 0xA076_1D64_78BD_642F;
        z = (z ^ (z >> 33)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        z = (z ^ (z >> 33)).wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        Self(z ^ (z >> 33))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn index(&mut self, len: usize) -> usize {
        (self.next() % len.max(1) as u64) as usize
    }

    fn of<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[self.index(options.len())]
    }

    /// `true` one time out of `n`.
    fn chance(&mut self, n: usize) -> bool {
        self.index(n) == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;
    use crate::api::models::fixtures::track;
    use uuid::Uuid;

    fn tracks() -> Vec<Track> {
        let mut tracks: Vec<Track> = (1..=3).map(track).collect();
        for (ix, t) in tracks.iter_mut().enumerate() {
            t.title = ["Notti di Luglio", "Luce Lontana", "Il Mare d'Inverno"][ix].to_owned();
            t.artist =
                ArtistRef::new(Uuid::from_u128(90 + ix as u128), ["Sara Bianchi", "Nova", "I Cieli"][ix]);
        }
        tracks
    }

    fn script(set_number: u32, seed: u64, hour: u8, vibe: DjVibe, voice: DjVoice) -> String {
        let tracks = tracks();
        generate_dj_script(&DjScriptContext {
            display_name: Some("Marco Rossi"),
            hour,
            vibe,
            voice,
            set_number,
            top_artist: Some(("Sara Bianchi", 47)),
            tracks: &tracks,
            seed,
            request: None,
        })
    }

    #[test]
    fn a_request_is_said_instead_of_the_mood() {
        let tracks = tracks();
        for seed in 0..40 {
            let text = generate_dj_script(&DjScriptContext {
                display_name: None,
                hour: 20,
                vibe: DjVibe::Energia,
                voice: DjVoice::Diego,
                set_number: 2,
                top_artist: None,
                tracks: &tracks,
                seed,
                request: Some("rock anni 80"),
            });
            assert!(text.contains("rock anni 80"), "{text}");
            assert!(text.chars().count() <= TARGET_SCRIPT_CHARS, "{text}");
        }
    }

    #[test]
    fn the_first_set_greets_by_the_time_of_day_and_names_the_listener_and_the_first_tracks() {
        let seeds = 0..40u64;
        let by = |hour: u8, words: &[&str]| {
            for seed in seeds.clone() {
                let text = script(1, seed, hour, DjVibe::Notturno, DjVoice::Diego);
                assert!(words.iter().any(|w| text.contains(w)), "{hour}h seed {seed}: {text}");
                assert!(text.contains("Marco"), "{text}");
                assert!(!text.contains("Rossi"), "only the first name: {text}");
                assert!(text.contains("Notti di Luglio"), "{text}");
                assert!(text.contains("Sara Bianchi"), "{text}");
            }
        };
        by(8, &["buongiorno", "Buongiorno"]);
        by(14, &["pomeriggio", "Eccoci"]);
        by(20, &["buonasera", "Buonasera"]);
        by(2, &["notte", "Buonanotte", "compagnia"]);
    }

    #[test]
    fn a_script_is_short_natural_and_always_within_the_limit() {
        for set_number in [1, 2, 5] {
            for hour in [3, 8, 15, 20] {
                for vibe in DjVibe::ALL {
                    for voice in DjVoice::ALL {
                        for seed in 0..25u64 {
                            let text = script(set_number, seed, hour, vibe, voice);
                            let len = text.chars().count();
                            assert!(len <= MAX_DJ_SCRIPT_CHARS, "{len}: {text}");
                            assert!(len <= TARGET_SCRIPT_CHARS, "{len} over the target: {text}");
                            assert!(len >= 70, "{len} too short: {text}");
                            assert!(text.ends_with(['.', '!']), "ends on a full stop: {text}");
                            assert!(!text.contains("  "), "{text}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn no_stats_quotes_or_symbols_the_voice_would_read_badly() {
        for seed in 0..120u64 {
            for set_number in [1, 2] {
                let text = script(set_number, seed, 20, DjVibe::Energia, DjVoice::Isabella);
                assert!(!text.chars().any(|c| c.is_ascii_digit()), "no numbers: {text}");
                for bad in ['"', '“', '”', '«', '»', '(', ')', '[', ']', '&', '#', '*', '_', '/', '…']
                {
                    assert!(!text.contains(bad), "{bad:?} in {text}");
                }
            }
        }
    }

    #[test]
    fn the_same_seed_says_the_same_and_other_seeds_vary() {
        let a = script(1, 11, 9, DjVibe::Auto, DjVoice::Giuseppe);
        assert_eq!(a, script(1, 11, 9, DjVibe::Auto, DjVoice::Giuseppe));
        let distinct: std::collections::HashSet<String> =
            (0..40u64).map(|seed| script(1, seed, 9, DjVibe::Auto, DjVoice::Giuseppe)).collect();
        assert!(distinct.len() >= 25, "only {} different scripts out of 40", distinct.len());
        let later: std::collections::HashSet<String> =
            (0..40u64).map(|seed| script(2, seed, 9, DjVibe::Auto, DjVoice::Giuseppe)).collect();
        assert!(later.len() >= 25, "only {} different later scripts out of 40", later.len());
    }

    #[test]
    fn later_sets_do_not_introduce_the_dj_again() {
        for seed in 0..60u64 {
            let first = script(1, seed, 9, DjVibe::Energia, DjVoice::Diego);
            let later = script(2, seed, 9, DjVibe::Energia, DjVoice::Diego);
            assert!(!later.contains("Buongiorno") && !later.contains("buongiorno"), "{later}");
            assert!(!later.contains("Psytify") && !later.contains("Sono Diego"), "{later}");
            assert_ne!(first, later);
        }
        // The first set introduces the DJ by the voice's name at least some of the time.
        assert!(
            (0..40u64).any(|seed| script(1, seed, 9, DjVibe::Auto, DjVoice::Isabella).contains("Isabella"))
        );
        assert!(
            (0..40u64).any(|seed| script(1, seed, 9, DjVibe::Auto, DjVoice::Giuseppe).contains("Giuseppe"))
        );
    }

    #[test]
    fn the_voices_have_their_own_character() {
        let said = |voice| {
            (0..80u64).map(|seed| script(1, seed, 9, DjVibe::Auto, voice)).collect::<Vec<_>>().join(" ")
        };
        assert!(said(DjVoice::Diego).contains("Si parte!"));
        assert!(said(DjVoice::Isabella).contains("Resta con me."));
        assert!(said(DjVoice::Giuseppe).contains("Con calma, senza fretta."));
        assert!(!said(DjVoice::Giuseppe).contains("Si parte!"));
    }

    #[test]
    fn without_a_name_or_tracks_the_script_still_reads_well() {
        let text = generate_dj_script(&DjScriptContext {
            display_name: None,
            hour: 9,
            vibe: DjVibe::Auto,
            voice: DjVoice::Diego,
            set_number: 1,
            top_artist: None,
            tracks: &[],
            seed: 3,
            request: None,
        });
        assert!(
            !text.is_empty() && !text.contains(" ,") && !text.contains("{") && !text.contains("  "),
            "{text}"
        );
        let odd = generate_dj_script(&DjScriptContext {
            display_name: Some("xX_Ma7_Xx"),
            hour: 9,
            vibe: DjVibe::Auto,
            voice: DjVoice::Diego,
            set_number: 2,
            top_artist: None,
            tracks: &tracks()[..1],
            seed: 3,
            request: None,
        });
        assert!(!odd.contains("xX_"), "a name a voice cannot say is left out: {odd}");
        assert!(!odd.contains(" ,") && !odd.contains("{"), "{odd}");
    }

    #[test]
    fn very_long_names_never_push_the_script_past_the_limit() {
        let mut tracks = tracks();
        for t in &mut tracks {
            t.title = "Una canzone dal titolo davvero troppo lungo per essere detta tutta in una volta sola "
                .repeat(3);
            t.artist = ArtistRef::new(
                Uuid::from_u128(1),
                "Un artista con un nome altrettanto lungo e articolato ".repeat(3),
            );
        }
        for seed in 0..30u64 {
            let text = generate_dj_script(&DjScriptContext {
                display_name: Some("Marco"),
                hour: 9,
                vibe: DjVibe::Auto,
                voice: DjVoice::Diego,
                set_number: 1,
                top_artist: Some(("Un artista con un nome altrettanto lungo e articolato", 9)),
                tracks: &tracks,
                seed,
                request: None,
            });
            assert!(text.chars().count() <= MAX_DJ_SCRIPT_CHARS, "{text}");
            assert!(text.ends_with(['.', '!']), "{text}");
        }
    }

    #[test]
    fn names_are_cleaned_for_the_voice() {
        assert_eq!(speakable("Hurt (Remastered 2011)"), "Hurt");
        assert_eq!(speakable("Song [Live] (feat. Someone)"), "Song");
        assert_eq!(speakable("Simon & Garfunkel"), "Simon e Garfunkel");
        assert_eq!(speakable("Roxette - Remastered 2009"), "Roxette");
        assert_eq!(speakable("Come Together - Live at Wembley"), "Come Together");
        assert_eq!(speakable("Notte - Di Sole"), "Notte, Di Sole");
        assert_eq!(speakable("AC/DC"), "AC DC");
        assert_eq!(speakable("WEEKND"), "Weeknd");
        assert_eq!(speakable("THE WEEKND"), "THE Weeknd");
        assert_eq!(speakable("U2"), "U2");
        assert_eq!(speakable("A$AP Rocky"), "As AP Rocky".replace("As AP", "AsAP"));
        assert_eq!(speakable("\"Quoted\" Title"), "Quoted Title");
        assert_eq!(speakable("Hey Ya!"), "Hey Ya");
        assert_eq!(speakable("L\u{2019}ESTATE"), "L'estate");
        assert_eq!(speakable("  ***  "), "");
        let long =
            speakable("Questo titolo è decisamente troppo lungo per essere letto ad alta voce tutto intero");
        assert!(long.chars().count() <= MAX_NAME_CHARS && !long.ends_with(' '), "{long}");
        assert_eq!(speakable("日本語の曲"), "日本語の曲");
    }

    #[test]
    fn a_name_marker_puts_the_punctuation_where_it_belongs() {
        assert_eq!(with_name("Buongiorno{,n}.", Some("Marco")), "Buongiorno, Marco.");
        assert_eq!(with_name("Buongiorno{,n}.", None), "Buongiorno.");
        assert_eq!(with_name("Ehi{ n}, ciao.", Some("Ada")), "Ehi Ada, ciao.");
        assert_eq!(with_name("Ehi{ n}, ciao.", None), "Ehi, ciao.");
        assert_eq!(with_name("Musica{ per n}.", Some("Ada")), "Musica per Ada.");
        assert_eq!(with_name("Aria{, n}.", Some("Ada")), "Aria, Ada.");
    }

    #[test]
    fn an_empty_artist_or_title_falls_back_without_breaking_the_line() {
        let mut t = tracks();
        t[0].title = "(((".into();
        let text = generate_dj_script(&DjScriptContext {
            display_name: None,
            hour: 9,
            vibe: DjVibe::Auto,
            voice: DjVoice::Diego,
            set_number: 2,
            top_artist: None,
            tracks: &t,
            seed: 5,
            request: None,
        });
        assert!(!text.contains(" ,") && !text.contains("  "), "{text}");
    }
}
