//! Which video is a music video of a track, and which is the best of several. Pure: no network, no
//! clock, no state; the frontends and the video domain call it with what the server tells about a video.
//!
//! **What the listener wants** (owner, 2026-12-10): the video shows *in place of the lyrics*, so it
//! must be something worth watching instead of reading. In this order:
//!
//! 1. the official music video ([`ClipKind::Official`]): the artist's own channel, a VEVO or label channel,
//!    with «Official Video», «Official Music Video», «(Video)» in the title and a length fitting a
//!    studio or cinematic cut (up to +60% for intros and outros);
//! 2. a live recording ([`ClipKind::Live`]): «Live», «Live at», «Concert», «Unplugged», «Session», whose length
//!    may differ much more from the track's;
//! 3. a visualizer ([`ClipKind::Visualizer`]): an official or non-static animated visualizer/visualiser;
//! 4. any other relevant music video ([`ClipKind::Other`]): the right song by the right artist, with
//!    nothing that says it is not a performance.
//!
//! **What is never a music video** ([`Reject`]): lyric videos (everything whose point is to read the words:
//! «Lyrics», «Lyric Video», «Testo», «Letra», «Paroles»), audio-only uploads («Audio», «Official
//! Audio», the auto-generated «- Topic» channels, a still image with the song), altered versions (sped up,
//! slowed, 8D, nightcore, reverb, remix), covers, karaoke, reactions, tutorials, teasers, a video whose title does not
//! name the track and the artist, and a video whose length does not fit the track.
//!
//! **What the markers are compared with.** A word that is part of the track's own title or of the artist's name
//! is not a marker: «Live Forever» (Oasis) is not a live recording, «Cover Me» is not a cover, a band called
//! «Lyrics Born» is not a lyric video. The title and the artist are cut out of the candidate's title before the
//! markers are looked for.
//!
//! **Without metadata** the core cannot judge: a server that says nothing about the video it serves (today's
//! backend) is trusted, and [`judge`] is only asked when the server describes it ([`Candidate`]).

use std::time::Duration;

/// The track the video must belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub duration: Duration,
}

/// A video the server describes. `duration` is `None` when it does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The server's name for it (an address or an id): carried through so the caller knows which one won.
    pub id: String,
    pub title: String,
    /// The channel that published it.
    pub channel: String,
    pub duration: Option<Duration>,
    /// The upload is a still image with the song (the server knows it from the video's own tags).
    pub still_image: bool,
}

/// What a video is, best first: `Official` > `Live` > `Visualizer` > `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClipKind {
    Other,
    Visualizer,
    Live,
    Official,
}

/// Why a video is not a music video of the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reject {
    /// The title does not name the track, or the artist is nowhere in the title or the channel.
    NotTheTrack,
    /// A lyric video: the words are the point.
    Lyrics,
    /// An audio upload: «Audio», «Official Audio», a «- Topic» channel, a still image.
    AudioOnly,
    /// Sped up, slowed, 8D, nightcore, reverb, remix, instrumental, mashup.
    Altered,
    /// A cover, a karaoke, a reaction, a tutorial, a teaser, an interview: not the artist playing the song.
    NotAPerformance,
    /// The length does not fit the track (too short, or a full-concert upload).
    Duration,
}

/// The judgement on one video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accept(ClipKind),
    Reject(Reject),
}

impl Verdict {
    /// The video can replace the lyrics.
    pub fn accepted(self) -> bool {
        matches!(self, Self::Accept(_))
    }
}

/// An accepted video with the score that orders it among its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub candidate: Candidate,
    pub kind: ClipKind,
    /// Within a kind, the higher the better.
    pub score: u32,
}

/// A studio video may differ from the track by at most this much (an intro, an outro, a spoken scene)...
const STUDIO_SLACK: Duration = Duration::from_secs(20);
/// ...or by this share of the track, whichever is more.
const STUDIO_SHARE_PERCENT: u64 = 12;
/// A cinematic official music video may be at least this percent of the track...
const OFFICIAL_SHORTEST_PERCENT: u64 = 75;
/// ...and at most this percent (+60% for cinematic intros, outros, and narrative scenes).
const OFFICIAL_LONGEST_PERCENT: u64 = 160;
/// A live recording may be this much shorter than the track (a cut) in percent of it...
const LIVE_SHORTEST_PERCENT: u64 = 55;
/// ...and this much longer (an extended ending, a speech between songs), in percent and at least by [`LIVE_SLACK`].
const LIVE_LONGEST_PERCENT: u64 = 200;
const LIVE_SLACK: Duration = Duration::from_secs(90);
/// Any other video from a trusted channel (extended intros and outros) may be this percent of the track at the
/// shortest...
const OTHER_SHORTEST_PERCENT: u64 = 50;
/// ...and this percent at the longest.
const OTHER_LONGEST_PERCENT: u64 = 200;

/// Judges `candidate` for `track`.
pub fn judge(track: &Wanted<'_>, candidate: &Candidate) -> Verdict {
    judged(track, candidate).0
}

/// Every accepted candidate, the best first: by kind, then by how sure it is (official channel, the word
/// «official», a length that fits). Equal ones keep the order they came in.
pub fn rank(track: &Wanted<'_>, candidates: &[Candidate]) -> Vec<Ranked> {
    let mut ranked: Vec<Ranked> = candidates
        .iter()
        .filter_map(|candidate| match judged(track, candidate) {
            (Verdict::Accept(kind), score) => Some(Ranked { candidate: candidate.clone(), kind, score }),
            (Verdict::Reject(_), _) => None,
        })
        .collect();
    ranked.sort_by(|a, b| b.kind.cmp(&a.kind).then(b.score.cmp(&a.score)));
    ranked
}

/// The best candidate, if any is a music video of the track.
pub fn pick(track: &Wanted<'_>, candidates: &[Candidate]) -> Option<Ranked> {
    rank(track, candidates).into_iter().next()
}

fn judged(track: &Wanted<'_>, candidate: &Candidate) -> (Verdict, u32) {
    let reject = |why| (Verdict::Reject(why), 0);
    let title = tokens(&candidate.title);
    let channel = tokens(&candidate.channel);

    let artist_names = artist_names(track.artist);
    let in_channel = artist_names.iter().any(|name| in_squashed(&channel, name));
    let label_channel = channel.last().is_some_and(|last| last.ends_with("vevo"))
        || LABEL_WORDS.iter().any(|word| channel.iter().any(|token| token == word));
    let channel_official = in_channel || label_channel;

    // 1. A channel that only carries auto-generated audio, or a still image.
    //
    // Exception: a still image on a VEVO or label channel is kept as a last resort (`ClipKind::Other`, lowest
    // score, see below). A label's upload of a track with a still cover is often the only upload there is, and a
    // cover with the song is better than nothing when the listener asked for a video. The artist's own channel
    // is not enough on its own: it also carries plain audio uploads, which the listener does not want.
    let still_kept = candidate.still_image && label_channel;
    if channel_is_topic(&channel) || (candidate.still_image && !still_kept) {
        return reject(Reject::AudioOnly);
    }

    // 2. Is it the track by the artist? The words of the track's title and of the artist are taken out of
    // the title: what is left is what the uploader added.
    let wanted_title = phrases(track.title);
    let Some(rest) = remove_phrase(&title, &wanted_title) else {
        return reject(Reject::NotTheTrack);
    };
    let artist_in_title =
        artist_names.iter().find_map(|name| remove_phrase(&rest, std::slice::from_ref(name)));
    if !in_channel && artist_in_title.is_none() {
        return reject(Reject::NotTheTrack);
    }
    let rest = artist_in_title.unwrap_or(rest);

    // 3. What the uploader added.
    if let Some(why) = marker_reject(&rest) {
        return reject(why);
    }

    // 4. The kind.
    let live = LIVE_MARKERS.iter().any(|marker| has_phrase(&rest, marker));
    let visualizer = VISUALIZER_MARKERS.iter().any(|marker| has_phrase(&rest, marker));
    let marker_official = OFFICIAL_MARKERS.iter().any(|marker| has_phrase(&rest, marker));
    let marker_video = VIDEO_MARKERS.iter().any(|marker| has_phrase(&rest, marker));
    let kind = if still_kept {
        ClipKind::Other
    } else if live {
        ClipKind::Live
    } else if visualizer {
        ClipKind::Visualizer
    } else if (marker_official || marker_video) && channel_official {
        ClipKind::Official
    } else {
        ClipKind::Other
    };

    // 5. The length.
    let fit = match (candidate.duration, kind) {
        (None, _) => Fit::Unknown,
        (Some(length), ClipKind::Live) => live_fit(track.duration, length),
        (Some(length), ClipKind::Official) => official_fit(track.duration, length),
        // A trusted channel's plain upload may carry an extended intro or outro: wide tolerance. An upload
        // from an unknown channel keeps the strict studio slack, it is the likeliest to be the wrong video.
        (Some(length), ClipKind::Other) if channel_official => other_fit(track.duration, length),
        (Some(length), _) => studio_fit(track.duration, length),
    };
    if fit == Fit::No {
        return reject(Reject::Duration);
    }

    let score = u32::from(channel_official) * 30
        + u32::from(marker_official) * 20
        + u32::from(marker_video) * 10
        + match fit {
            Fit::Close => 15,
            Fit::Yes => 8,
            Fit::Unknown | Fit::No => 0,
        };
    // A kept still image is the last resort: it ranks below every other video of its kind.
    let score = if still_kept { 0 } else { score };
    (Verdict::Accept(kind), score)
}

/// A broader search for a track whose strict search found no video: the title without brackets, «feat.» or
/// remaster tails, and only the first artist (no album, no co-artists), e.g. «Despacito Luis Fonsi». Pure: the
/// server runs it, this only builds the words.
pub fn broaden_search(track: &Wanted<'_>) -> String {
    let title = clean_title(track.title);
    let title = if title.is_empty() { track.title.trim().to_owned() } else { title };
    let lower = track.artist.to_lowercase();
    let first = lower
        .split([',', '&', '/', ';', '×'])
        .flat_map(|part| part.split(" feat. "))
        .flat_map(|part| part.split(" and "))
        .map(str::trim)
        .find(|part| !part.is_empty());
    // The artist keeps its original letter case: cut it from the original string at the same place.
    let artist = first
        .and_then(|first| lower.find(first).map(|at| track.artist[at..at + first.len()].to_owned()))
        .unwrap_or_else(|| track.artist.trim().to_owned());
    format!("{title} {artist}").trim().to_owned()
}

// ---------- Length ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    No,
    Unknown,
    Yes,
    /// Within a few seconds of the track.
    Close,
}

fn studio_fit(track: Duration, video: Duration) -> Fit {
    let diff = track.abs_diff(video);
    let slack = STUDIO_SLACK.max(track * STUDIO_SHARE_PERCENT as u32 / 100);
    if diff <= Duration::from_secs(6) {
        Fit::Close
    } else if diff <= slack {
        Fit::Yes
    } else {
        Fit::No
    }
}

fn official_fit(track: Duration, video: Duration) -> Fit {
    let (track_ms, video_ms) = (track.as_millis() as u64, video.as_millis() as u64);
    if track_ms == 0 {
        return Fit::Unknown;
    }
    if track.abs_diff(video) <= Duration::from_secs(6) {
        return Fit::Close;
    }
    let shortest = track_ms * OFFICIAL_SHORTEST_PERCENT / 100;
    let longest = (track_ms * OFFICIAL_LONGEST_PERCENT / 100).max(track_ms + STUDIO_SLACK.as_millis() as u64);
    if video_ms < shortest || video_ms > longest { Fit::No } else { Fit::Yes }
}

/// A video of the kind [`ClipKind::Other`] from a trusted channel: between [`OTHER_SHORTEST_PERCENT`] and
/// [`OTHER_LONGEST_PERCENT`] of the track.
fn other_fit(track: Duration, video: Duration) -> Fit {
    let (track_ms, video_ms) = (track.as_millis() as u64, video.as_millis() as u64);
    if track_ms == 0 {
        return Fit::Unknown;
    }
    if track.abs_diff(video) <= Duration::from_secs(6) {
        return Fit::Close;
    }
    if video_ms < track_ms * OTHER_SHORTEST_PERCENT / 100 || video_ms > track_ms * OTHER_LONGEST_PERCENT / 100
    {
        Fit::No
    } else {
        Fit::Yes
    }
}

fn live_fit(track: Duration, video: Duration) -> Fit {
    let (track_ms, video_ms) = (track.as_millis() as u64, video.as_millis() as u64);
    if track_ms == 0 {
        return Fit::Unknown;
    }
    let shortest = track_ms * LIVE_SHORTEST_PERCENT / 100;
    let longest = (track_ms * LIVE_LONGEST_PERCENT / 100).max(track_ms + LIVE_SLACK.as_millis() as u64);
    if video_ms < shortest || video_ms > longest {
        Fit::No
    } else if studio_fit(track, video) == Fit::Close {
        Fit::Close
    } else {
        Fit::Yes
    }
}

// ---------- Words ----------

/// Marker phrases, as normalised tokens.
const LIVE_MARKERS: &[&[&str]] = &[
    &["live"],
    &["concert"],
    &["in", "concert"],
    &["unplugged"],
    &["session"],
    &["sessions"],
    &["tiny", "desk"],
    &["dal", "vivo"],
    &["en", "vivo"],
    &["en", "directo"],
    &["en", "concert"],
    &["en", "direct"],
    &["ライブ"],
];

const OFFICIAL_MARKERS: &[&[&str]] = &[
    &["official", "video"],
    &["official", "music", "video"],
    &["official", "musicvideo"],
    &["official", "hd", "video"],
    &["video", "ufficiale"],
    &["videoclip", "ufficiale"],
    &["video", "clip", "ufficiale"],
    &["video", "oficial"],
    &["videoclip", "oficial"],
    &["clip", "officiel"],
    &["video", "officielle"],
    &["official", "mv"],
    &["mv"],
    // «M/V» (K-Pop and other Asian music videos) is split into «m» and «v» by the tokeniser.
    &["m", "v"],
    &["music", "film"],
];

const VIDEO_MARKERS: &[&[&str]] =
    &[&["video"], &["music", "video"], &["videoclip"], &["video", "clip"], &["clip"]];

const VISUALIZER_MARKERS: &[&[&str]] = &[
    &["visualizer"],
    &["visualiser"],
    &["official", "visualizer"],
    &["official", "visualiser"],
    &["animated"],
];

/// Words that mark a label's or a distributor's channel, beside the artist's own name and VEVO.
const LABEL_WORDS: &[&str] = &[
    "records",
    "recordings",
    "music",
    "official",
    "vevo",
    "entertainment",
    "columbia",
    "parlophone",
    "interscope",
    "atlantic",
    "polydor",
    "domino",
    "sony",
    "universal",
    "warner",
];

/// (the phrase, what it says) in the order they are tried: a lyric video that is also «Official» is a lyric video.
const REJECT_MARKERS: &[(&[&str], Reject)] = &[
    (&["lyrics"], Reject::Lyrics),
    (&["lyric"], Reject::Lyrics),
    (&["testo"], Reject::Lyrics),
    (&["letra"], Reject::Lyrics),
    (&["letras"], Reject::Lyrics),
    (&["paroles"], Reject::Lyrics),
    (&["parole"], Reject::Lyrics),
    (&["songtext"], Reject::Lyrics),
    (&["歌詞"], Reject::Lyrics),
    (&["가사"], Reject::Lyrics),
    (&["audio"], Reject::AudioOnly),
    (&["art", "track"], Reject::AudioOnly),
    (&["full", "album"], Reject::AudioOnly),
    (&["album", "stream"], Reject::AudioOnly),
    (&["sped", "up"], Reject::Altered),
    (&["speed", "up"], Reject::Altered),
    (&["spedup"], Reject::Altered),
    (&["slowed"], Reject::Altered),
    (&["reverb"], Reject::Altered),
    (&["8d"], Reject::Altered),
    (&["nightcore"], Reject::Altered),
    (&["bass", "boosted"], Reject::Altered),
    (&["reversed"], Reject::Altered),
    (&["remix"], Reject::Altered),
    (&["mashup"], Reject::Altered),
    (&["instrumental"], Reject::Altered),
    (&["acapella"], Reject::Altered),
    (&["karaoke"], Reject::NotAPerformance),
    (&["cover"], Reject::NotAPerformance),
    (&["covers"], Reject::NotAPerformance),
    (&["reaction"], Reject::NotAPerformance),
    (&["reacts"], Reject::NotAPerformance),
    (&["reacting"], Reject::NotAPerformance),
    (&["tutorial"], Reject::NotAPerformance),
    (&["lesson"], Reject::NotAPerformance),
    (&["how", "to", "play"], Reject::NotAPerformance),
    (&["backing", "track"], Reject::NotAPerformance),
    (&["teaser"], Reject::NotAPerformance),
    (&["trailer"], Reject::NotAPerformance),
    (&["behind", "the", "scenes"], Reject::NotAPerformance),
    (&["making", "of"], Reject::NotAPerformance),
    (&["interview"], Reject::NotAPerformance),
    (&["shorts"], Reject::NotAPerformance),
];

fn marker_reject(rest: &[String]) -> Option<Reject> {
    REJECT_MARKERS.iter().find(|(phrase, _)| has_phrase(rest, phrase)).map(|(_, why)| *why)
}

fn channel_is_topic(channel: &[String]) -> bool {
    channel.last().is_some_and(|last| last == "topic")
}

/// Lower case, no accents, no apostrophes; every other run of characters that are not letters or digits is a
/// separator. A run of Japanese or Korean is one word.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        match fold(c) {
            Some(folded) => word.push_str(&folded),
            None if matches!(c, '\'' | '’' | '‘' | '`') => {}
            None => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
            }
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// The lower-case, accent-free form of a letter or digit; `None` for a separator.
fn fold(c: char) -> Option<String> {
    if !c.is_alphanumeric() {
        return None;
    }
    let lower: String = c.to_lowercase().collect();
    let plain = match lower.as_str() {
        "à" | "á" | "â" | "ã" | "ä" | "å" | "ā" => "a",
        "è" | "é" | "ê" | "ë" | "ē" => "e",
        "ì" | "í" | "î" | "ï" | "ī" => "i",
        "ò" | "ó" | "ô" | "õ" | "ö" | "ø" | "ō" => "o",
        "ù" | "ú" | "û" | "ü" | "ū" => "u",
        "ç" | "ć" | "č" => "c",
        "ñ" | "ń" => "n",
        "ý" | "ÿ" => "y",
        "ß" => "ss",
        "š" | "ś" => "s",
        "ž" | "ź" | "ż" => "z",
        "æ" => "ae",
        "œ" => "oe",
        _ => return Some(lower),
    };
    Some(plain.to_owned())
}

/// What the track's title can be found as in a video's title: the whole title first, then without the
/// parts that uploaders leave out («(Remastered 2009)», «feat. X», «- Radio Edit»).
fn phrases(title: &str) -> Vec<Vec<String>> {
    let whole = tokens(title);
    let cleaned = tokens(&clean_title(title));
    let mut out = vec![whole];
    if !cleaned.is_empty() && out[0] != cleaned {
        out.push(cleaned);
    }
    out.retain(|phrase| !phrase.is_empty());
    out
}

/// The title without brackets, without «feat./ft./with …» and without a «- … remaster/version/edit/mix» tail.
fn clean_title(title: &str) -> String {
    let mut depth = 0u32;
    let mut plain = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' | '{' | '「' | '【' | '（' => depth += 1,
            ')' | ']' | '}' | '」' | '】' | '）' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let lower = plain.to_lowercase();
    let mut cut = plain.len();
    for marker in [" feat.", " feat ", " ft.", " ft ", " featuring ", " with "] {
        if let Some(at) = lower.find(marker) {
            cut = cut.min(at);
        }
    }
    if let Some(at) = lower.find(" - ") {
        let tail = &lower[at + 3..];
        let suffix =
            ["remaster", "version", "edit", "mix", "mono", "stereo", "single", "deluxe", "anniversary"];
        if suffix.iter().any(|word| tail.contains(word)) {
            cut = cut.min(at);
        }
    }
    plain.truncate(cut);
    plain.trim().to_owned()
}

/// «A, B & C feat. D» is each of the artists that can be found by the main name: the whole name and its
/// parts, as token phrases.
fn artist_names(artist: &str) -> Vec<Vec<String>> {
    let mut names = vec![tokens(artist)];
    let lower = artist.to_lowercase();
    for part in lower
        .split([',', '&', '/', ';', '×'])
        .flat_map(|part| part.split(" feat. "))
        .flat_map(|part| part.split(" and "))
    {
        let part = tokens(part);
        if !part.is_empty() && !names.contains(&part) {
            names.push(part);
        }
    }
    names.retain(|name| !name.is_empty());
    names
}

/// `text` without the first place where `phrase` (or one of `options` through [`remove_phrase`]) appears whole;
/// `None` if it does not appear. A phrase of Japanese or Korean also matches inside a longer run.
fn remove_phrase(text: &[String], options: &[Vec<String>]) -> Option<Vec<String>> {
    for phrase in options {
        if let Some(at) = find_phrase(text, phrase) {
            let mut rest = text.to_vec();
            rest.drain(at..at + phrase.len());
            return Some(rest);
        }
        // Japanese and Korean have no spaces: «YOASOBI夜に駆ける» is one run.
        if phrase.len() == 1
            && phrase[0].chars().any(is_cjk)
            && let Some(at) = text.iter().position(|token| token.contains(&phrase[0]))
        {
            let mut rest = text.to_vec();
            rest[at] = rest[at].replacen(&phrase[0], "", 1);
            rest.retain(|token| !token.is_empty());
            return Some(rest);
        }
    }
    None
}

fn find_phrase(text: &[String], phrase: &[String]) -> Option<usize> {
    if phrase.is_empty() || phrase.len() > text.len() {
        return None;
    }
    (0..=text.len() - phrase.len()).find(|&at| text[at..at + phrase.len()] == *phrase)
}

fn has_phrase(text: &[String], phrase: &[&str]) -> bool {
    !phrase.is_empty()
        && phrase.len() <= text.len()
        && (0..=text.len() - phrase.len())
            .any(|at| text[at..at + phrase.len()].iter().zip(phrase).all(|(a, b)| a == b))
}

/// The artist's name inside a channel's name, which has no fixed spacing («RadioheadVEVO», «Radiohead Official»).
fn in_squashed(channel: &[String], name: &[String]) -> bool {
    let (channel, name) = (channel.concat(), name.concat());
    !name.is_empty() && channel.contains(&name)
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn video(title: &str, channel: &str, length: u64) -> Candidate {
        Candidate {
            id: title.to_owned(),
            title: title.to_owned(),
            channel: channel.to_owned(),
            duration: Some(secs(length)),
            still_image: false,
        }
    }

    fn creep() -> Wanted<'static> {
        Wanted { title: "Creep", artist: "Radiohead", duration: secs(238) }
    }

    fn verdict(track: &Wanted<'_>, title: &str, channel: &str, length: u64) -> Verdict {
        judge(track, &video(title, channel, length))
    }

    #[test]
    fn an_official_video_on_the_artists_channel_is_official() {
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Official Video)", "Radiohead", 236),
            Verdict::Accept(ClipKind::Official)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep", "RadioheadVEVO", 240),
            Verdict::Accept(ClipKind::Other),
            "a plain title on a VEVO channel has no word that says it is a video"
        );
    }

    #[test]
    fn vevo_and_label_channels_count_as_official() {
        let track = Wanted { title: "Blinding Lights", artist: "The Weeknd", duration: secs(200) };
        assert_eq!(
            verdict(&track, "The Weeknd - Blinding Lights (Official Video)", "TheWeekndVEVO", 262),
            Verdict::Accept(ClipKind::Official),
            "a cinematic official video (+31%) fits within +60%"
        );
        assert_eq!(
            verdict(&track, "The Weeknd - Blinding Lights (Official Video)", "TheWeekndVEVO", 340),
            Verdict::Reject(Reject::Duration),
            "140 s longer (+70%) exceeds +60%"
        );
        assert_eq!(
            verdict(&track, "The Weeknd - Blinding Lights (Official Music Video)", "TheWeekndVEVO", 205),
            Verdict::Accept(ClipKind::Official)
        );
        let label = Wanted { title: "Bad Guy", artist: "Billie Eilish", duration: secs(194) };
        assert_eq!(
            verdict(&label, "Bad Guy (Official Music Video)", "Interscope Records", 194),
            Verdict::Reject(Reject::NotTheTrack),
            "neither the title nor the channel names the artist"
        );
        assert_eq!(
            verdict(&label, "Billie Eilish - bad guy (Official Music Video)", "Interscope Records", 194),
            Verdict::Accept(ClipKind::Official)
        );
    }

    #[test]
    fn the_word_official_on_someone_elses_channel_is_only_a_relevant_video() {
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Official Video)", "Rock Reuploads HD", 237),
            Verdict::Accept(ClipKind::Other)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep", "Radiohead", 238),
            Verdict::Accept(ClipKind::Other),
            "a plain upload on the artist's channel could be the audio: not trusted as the official video"
        );
    }

    #[test]
    fn italian_spanish_french_and_japanese_markers_are_official_markers() {
        let track = Wanted { title: "Albachiara", artist: "Vasco Rossi", duration: secs(262) };
        assert_eq!(
            verdict(&track, "Vasco Rossi - Albachiara (Videoclip Ufficiale)", "Vasco Rossi", 265),
            Verdict::Accept(ClipKind::Official)
        );
        let es = Wanted { title: "Despacito", artist: "Luis Fonsi", duration: secs(229) };
        assert_eq!(
            verdict(&es, "Luis Fonsi - Despacito ft. Daddy Yankee (Video Oficial)", "Luis Fonsi", 282),
            Verdict::Accept(ClipKind::Official),
            "cinematic official video (+23%) fits within +60%"
        );
        assert_eq!(
            verdict(&es, "Luis Fonsi - Despacito ft. Daddy Yankee (Video Oficial)", "LuisFonsiVEVO", 232),
            Verdict::Accept(ClipKind::Official)
        );
        let fr = Wanted { title: "Alors on danse", artist: "Stromae", duration: secs(206) };
        assert_eq!(
            verdict(&fr, "Stromae - Alors on danse (Clip officiel)", "Stromae", 210),
            Verdict::Accept(ClipKind::Official)
        );
        let jp = Wanted { title: "夜に駆ける", artist: "YOASOBI", duration: secs(262) };
        assert_eq!(
            verdict(&jp, "YOASOBI「夜に駆ける」 Official Music Video", "Ayase / YOASOBI", 264),
            Verdict::Accept(ClipKind::Official)
        );
        assert_eq!(
            verdict(&jp, "YOASOBI「夜に駆ける」 Official Lyric Video", "Ayase / YOASOBI", 262),
            Verdict::Reject(Reject::Lyrics)
        );
    }

    #[test]
    fn live_recordings_are_second_and_may_differ_in_length() {
        let live = verdict(&creep(), "Radiohead - Creep (Live at Glastonbury 2003)", "Glastonbury", 301);
        assert_eq!(live, Verdict::Accept(ClipKind::Live));
        for title in [
            "Radiohead - Creep (Unplugged)",
            "Radiohead - Creep (Live in Concert)",
            "Radiohead - Creep | Tiny Desk Concert",
            "Radiohead - Creep (BBC Session)",
            "Radiohead - Creep (Live from the Basement)",
            "Radiohead - Creep (dal vivo)",
        ] {
            assert_eq!(
                verdict(&creep(), title, "Radiohead", 270),
                Verdict::Accept(ClipKind::Live),
                "{title}"
            );
        }
        // A concert upload of 90 minutes is not the song.
        assert_eq!(
            verdict(&creep(), "Radiohead - Live at Glastonbury 2003 Creep (Full Concert)", "Radiohead", 5400),
            Verdict::Reject(Reject::Duration)
        );
        // A 30 second excerpt of a live is not the song either.
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Live)", "Radiohead", 40),
            Verdict::Reject(Reject::Duration)
        );
    }

    #[test]
    fn a_title_that_contains_live_or_cover_is_not_a_marker() {
        let oasis = Wanted { title: "Live Forever", artist: "Oasis", duration: secs(276) };
        assert_eq!(
            verdict(&oasis, "Oasis - Live Forever (Official Video)", "Oasis", 280),
            Verdict::Accept(ClipKind::Official),
            "«Live» is the song's own word"
        );
        assert_eq!(
            verdict(&oasis, "Oasis - Live Forever (Live at Knebworth 1996)", "Oasis", 290),
            Verdict::Accept(ClipKind::Live)
        );
        let cover_me = Wanted { title: "Cover Me", artist: "Bruce Springsteen", duration: secs(207) };
        assert_eq!(
            verdict(&cover_me, "Bruce Springsteen - Cover Me (Official Video)", "Bruce Springsteen", 208),
            Verdict::Accept(ClipKind::Official)
        );
        assert_eq!(
            verdict(&cover_me, "Cover Me - Bruce Springsteen (cover by Anna)", "Anna Plays", 205),
            Verdict::Reject(Reject::NotAPerformance)
        );
        let band = Wanted { title: "Rapper's Block", artist: "Lyrics Born", duration: secs(210) };
        assert_eq!(
            verdict(&band, "Lyrics Born - Rapper's Block (Official Video)", "Lyrics Born", 211),
            Verdict::Accept(ClipKind::Official),
            "the artist's name is not a marker either"
        );
    }

    #[test]
    fn lyric_videos_are_never_music_videos() {
        for title in [
            "Radiohead - Creep (Lyrics)",
            "Radiohead - Creep (Lyric Video)",
            "Radiohead - Creep (Official Lyric Video)",
            "Radiohead - Creep [Official Video] with lyrics",
            "Radiohead - Creep (Testo)",
            "Radiohead - Creep (Letra / Lyrics)",
            "Radiohead - Creep (Paroles)",
            "Radiohead - Creep (Sub. Español + Lyrics)",
            "Radiohead - Creep 歌詞",
        ] {
            assert_eq!(
                verdict(&creep(), title, "Radiohead", 238),
                Verdict::Reject(Reject::Lyrics),
                "{title}"
            );
        }
    }

    #[test]
    fn moving_visualizers_are_accepted_while_still_or_lyric_visualizers_are_rejected() {
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Official Visualizer)", "Radiohead", 238),
            Verdict::Accept(ClipKind::Visualizer)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Visualiser)", "Radiohead", 238),
            Verdict::Accept(ClipKind::Visualizer)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Lyrics Visualizer)", "Radiohead", 238),
            Verdict::Reject(Reject::Lyrics)
        );
        let mut still = video("Radiohead - Creep (Official Visualizer)", "Radiohead", 238);
        still.still_image = true;
        assert_eq!(judge(&creep(), &still), Verdict::Reject(Reject::AudioOnly));
    }

    #[test]
    fn audio_uploads_topic_channels_and_still_images_are_rejected() {
        for title in [
            "Radiohead - Creep (Official Audio)",
            "Radiohead - Creep (Audio)",
            "Radiohead - Creep [Audio Only]",
            "Radiohead - Creep (Art Track)",
        ] {
            assert_eq!(
                verdict(&creep(), title, "Radiohead", 238),
                Verdict::Reject(Reject::AudioOnly),
                "{title}"
            );
        }
        assert_eq!(
            verdict(&creep(), "Creep", "Radiohead - Topic", 238),
            Verdict::Reject(Reject::AudioOnly),
            "the auto-generated channel"
        );
        let mut still = video("Radiohead - Creep (Official Video)", "Radiohead", 238);
        still.still_image = true;
        assert_eq!(judge(&creep(), &still), Verdict::Reject(Reject::AudioOnly));
    }

    #[test]
    fn altered_versions_covers_karaoke_reactions_and_tutorials_are_rejected() {
        for (title, why) in [
            ("Radiohead - Creep (Sped Up)", Reject::Altered),
            ("Radiohead - Creep (slowed + reverb)", Reject::Altered),
            ("Radiohead - Creep 8D Audio", Reject::AudioOnly),
            ("Radiohead - Creep (8D)", Reject::Altered),
            ("Radiohead - Creep Nightcore", Reject::Altered),
            ("Radiohead - Creep (Bass Boosted)", Reject::Altered),
            ("Radiohead - Creep (Remix)", Reject::Altered),
            ("Radiohead - Creep (Instrumental)", Reject::Altered),
            ("Radiohead - Creep (Karaoke Version)", Reject::NotAPerformance),
            ("Radiohead - Creep (Cover by Sam)", Reject::NotAPerformance),
            ("Radiohead - Creep | Drum Cover", Reject::NotAPerformance),
            ("Radiohead - Creep REACTION", Reject::NotAPerformance),
            ("Reacting to Radiohead - Creep for the first time", Reject::NotAPerformance),
            ("Radiohead - Creep Guitar Tutorial", Reject::NotAPerformance),
            ("Radiohead - Creep guitar lesson", Reject::NotAPerformance),
            ("Radiohead - Creep (Official Video Teaser)", Reject::NotAPerformance),
            ("Radiohead - Creep #shorts", Reject::NotAPerformance),
        ] {
            assert_eq!(verdict(&creep(), title, "Radiohead", 238), Verdict::Reject(why), "{title}");
        }
    }

    #[test]
    fn a_video_that_does_not_name_the_track_and_the_artist_is_rejected() {
        // Another song by the artist.
        assert_eq!(
            verdict(&creep(), "Radiohead - Karma Police (Official Video)", "Radiohead", 266),
            Verdict::Reject(Reject::NotTheTrack)
        );
        // The track by someone else.
        assert_eq!(
            verdict(&creep(), "Creep (Official Video)", "TLC", 270),
            Verdict::Reject(Reject::NotTheTrack)
        );
        assert_eq!(
            verdict(&creep(), "TLC - Creep (Official Video)", "TLC", 238),
            Verdict::Reject(Reject::NotTheTrack),
            "a track called Creep by another artist"
        );
        // A word that only looks like the title.
        assert_eq!(
            verdict(&creep(), "Radiohead - Creeping Death (Live)", "Radiohead", 238),
            Verdict::Reject(Reject::NotTheTrack)
        );
        // The artist only in the channel is enough.
        assert_eq!(
            verdict(&creep(), "Creep (Official Music Video)", "Radiohead", 238),
            Verdict::Accept(ClipKind::Official)
        );
    }

    #[test]
    fn remasters_features_and_accents_do_not_break_the_match() {
        let heroes = Wanted { title: "Heroes - 2017 Remaster", artist: "David Bowie", duration: secs(371) };
        assert_eq!(
            verdict(&heroes, "David Bowie - Heroes (Official Video)", "David Bowie", 377),
            Verdict::Accept(ClipKind::Official)
        );
        let feat = Wanted {
            title: "Despacito (feat. Daddy Yankee)",
            artist: "Luis Fonsi, Daddy Yankee",
            duration: secs(229),
        };
        assert_eq!(
            verdict(
                &feat,
                "Luis Fonsi - Despacito ft. Daddy Yankee (Official Music Video)",
                "LuisFonsiVEVO",
                229
            ),
            Verdict::Accept(ClipKind::Official)
        );
        let accented = Wanted { title: "Déjà vu", artist: "Beyoncé", duration: secs(240) };
        assert_eq!(
            verdict(&accented, "Beyonce - Deja Vu ft. Jay-Z (Official Video)", "Beyoncé", 244),
            Verdict::Accept(ClipKind::Official)
        );
        let dont = Wanted { title: "Don't Stop Me Now", artist: "Queen", duration: secs(209) };
        assert_eq!(
            verdict(&dont, "Queen - Dont Stop Me Now (Official Video)", "Queen Official", 212),
            Verdict::Accept(ClipKind::Official)
        );
    }

    #[test]
    fn a_studio_video_must_match_the_length_within_the_slack() {
        let video_at = |length| verdict(&creep(), "Radiohead - Creep (Official Video)", "Radiohead", length);
        assert_eq!(video_at(238), Verdict::Accept(ClipKind::Official));
        assert_eq!(video_at(238 + 25), Verdict::Accept(ClipKind::Official));
        assert_eq!(video_at(238 - 25), Verdict::Accept(ClipKind::Official));
        assert_eq!(
            video_at(238 + 140),
            Verdict::Accept(ClipKind::Official),
            "cinematic intro/outro within +60%"
        );
        assert_eq!(video_at(238 + 160), Verdict::Reject(Reject::Duration), "exceeds +60%");
        assert_eq!(video_at(60), Verdict::Reject(Reject::Duration), "a clip of the video");
        assert_eq!(video_at(3600), Verdict::Reject(Reject::Duration), "a loop");

        // Non-official studio uploads keep the tighter studio slack.
        let other_at =
            |length| verdict(&creep(), "Radiohead - Creep (Official Video)", "Rock Reuploads HD", length);
        assert_eq!(other_at(238 + 40), Verdict::Reject(Reject::Duration));
    }

    #[test]
    fn a_video_with_an_unknown_length_is_accepted_but_ranks_below_one_that_fits() {
        let mut unknown = video("Radiohead - Creep (Official Video)", "Radiohead", 0);
        unknown.duration = None;
        assert_eq!(judge(&creep(), &unknown), Verdict::Accept(ClipKind::Official));
        let fits = video("Radiohead - Creep (Official Video)", "Radiohead", 238);
        let ranked = rank(&creep(), &[unknown.clone(), fits.clone()]);
        assert_eq!(ranked[0].candidate.duration, fits.duration);
        assert_eq!(ranked[1].candidate.duration, None);
    }

    #[test]
    fn the_ranking_is_official_then_live_then_other_and_drops_the_rest() {
        let candidates = [
            video("Radiohead - Creep (Lyrics)", "Lyrics Channel", 238),
            video("Radiohead - Creep (Live at Glastonbury)", "Glastonbury", 280),
            video("Radiohead - Creep (Official Video)", "Rock Reuploads", 238),
            video("Radiohead - Creep (Official Audio)", "Radiohead", 238),
            video("Radiohead - Creep (Official Video)", "Radiohead", 238),
            video("Radiohead - Creep (Sped Up)", "TikTok Hits", 190),
            video("Radiohead - Creep (Official Video)", "RadioheadVEVO", 240),
        ];
        let ranked = rank(&creep(), &candidates);
        let kinds: Vec<(ClipKind, &str)> =
            ranked.iter().map(|ranked| (ranked.kind, ranked.candidate.channel.as_str())).collect();
        assert_eq!(
            kinds,
            [
                (ClipKind::Official, "Radiohead"),
                (ClipKind::Official, "RadioheadVEVO"),
                (ClipKind::Live, "Glastonbury"),
                (ClipKind::Other, "Rock Reuploads"),
            ],
            "the exact length ranks first, then the order given"
        );
        assert_eq!(pick(&creep(), &candidates).unwrap().kind, ClipKind::Official);
    }

    #[test]
    fn nothing_suitable_picks_nothing() {
        let candidates = [
            video("Radiohead - Creep (Lyrics)", "Lyrics Channel", 238),
            video("Creep - Radiohead", "Radiohead - Topic", 238),
            video("Radiohead - Creep (Official Audio)", "Radiohead", 238),
        ];
        assert!(rank(&creep(), &candidates).is_empty());
        assert_eq!(pick(&creep(), &candidates), None);
        assert_eq!(pick(&creep(), &[]), None);
    }

    #[test]
    fn a_live_beats_a_plain_upload_even_when_the_plain_one_fits_better() {
        let candidates = [
            video("Radiohead - Creep", "Some Uploader", 238),
            video("Radiohead - Creep (Live)", "Some Uploader", 290),
        ];
        assert_eq!(pick(&creep(), &candidates).unwrap().kind, ClipKind::Live);
    }

    #[test]
    fn a_plain_upload_on_a_trusted_channel_may_be_much_longer_or_shorter() {
        // 1.6x the track: beyond the studio slack, inside the wide tolerance for «Other».
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep", "Radiohead", 238 * 18 / 10),
            Verdict::Accept(ClipKind::Other)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep", "Radiohead", 130),
            Verdict::Accept(ClipKind::Other)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep", "Radiohead", 100),
            Verdict::Reject(Reject::Duration)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep", "Radiohead", 500),
            Verdict::Reject(Reject::Duration)
        );
    }

    #[test]
    fn animated_videos_are_visualizers() {
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Animated Video)", "Radiohead", 238),
            Verdict::Accept(ClipKind::Visualizer)
        );
    }

    #[test]
    fn mv_and_music_film_are_official_markers() {
        let kpop = Wanted { title: "Dynamite", artist: "BTS", duration: secs(199) };
        assert_eq!(
            verdict(&kpop, "BTS - Dynamite M/V", "HYBE LABELS Music", 199),
            Verdict::Accept(ClipKind::Official)
        );
        assert_eq!(
            verdict(&creep(), "Radiohead - Creep (Music Film)", "Radiohead", 240),
            Verdict::Accept(ClipKind::Official)
        );
    }

    #[test]
    fn a_still_image_on_a_label_channel_is_a_last_resort() {
        let mut still = video("Radiohead - Creep (Official Video)", "RadioheadVEVO", 238);
        still.still_image = true;
        assert_eq!(judge(&creep(), &still), Verdict::Accept(ClipKind::Other));
        // It ranks below any other video of its kind.
        let plain = video("Radiohead - Creep", "Some Uploader", 238);
        let ranked = rank(&creep(), &[still.clone(), plain.clone()]);
        assert_eq!(ranked[0].candidate, plain);
        assert_eq!(ranked[1].score, 0);
        // The auto-generated channels and unknown uploaders stay rejected.
        let mut topic = video("Creep", "Radiohead - Topic", 238);
        topic.still_image = true;
        assert_eq!(judge(&creep(), &topic), Verdict::Reject(Reject::AudioOnly));
        let mut stranger = video("Radiohead - Creep", "Some Uploader", 238);
        stranger.still_image = true;
        assert_eq!(judge(&creep(), &stranger), Verdict::Reject(Reject::AudioOnly));
        // Lyric and audio markers still reject it.
        let mut lyrics = video("Radiohead - Creep (Lyrics)", "RadioheadVEVO", 238);
        lyrics.still_image = true;
        assert_eq!(judge(&creep(), &lyrics), Verdict::Reject(Reject::Lyrics));
    }

    #[test]
    fn broader_search_is_the_clean_title_and_the_first_artist() {
        let track = Wanted {
            title: "Despacito (feat. Daddy Yankee) - Remastered 2019",
            artist: "Luis Fonsi, Daddy Yankee",
            duration: secs(229),
        };
        assert_eq!(broaden_search(&track), "Despacito Luis Fonsi");
        assert_eq!(broaden_search(&creep()), "Creep Radiohead");
        let and = Wanted { title: "Song", artist: "Simon and Garfunkel", duration: secs(100) };
        assert_eq!(broaden_search(&and), "Song Simon");
    }
}
