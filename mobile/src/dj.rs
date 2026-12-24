//! The DJ as the app sees it: the core's `DjView` as plain records (phase, vibe, voice, the DJ's words,
//! the set with its covers, the track on air) and the commands the DJ stage may send. The words on the
//! stage («DJ in onda», «DJ · Diego sta parlando», «Ora in onda · 2 di 5») are worded here, once, from the
//! real phase, as `desktop/src/app/dj_page.rs` words them, so the three frontends say the same thing.

use std::sync::Arc;

use psytify_core::api::Track;
use psytify_core::command::{Command, DjCmd, PlaybackCmd};
use psytify_core::snapshot::{
    DjAsk, DjAskState, DjPhase as CorePhase, DjVibe as CoreVibe, DjView, DjVoice as CoreVoice, PlaybackView,
};

use crate::playback::{TrackItem, count};

/// Where the DJ is, from the core's real phase: `Speaking` is the voice really playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DjPhase {
    Idle,
    /// The set and the spoken intro are being prepared.
    Preparing,
    /// The voice is playing; the song waits, silent, until it ends.
    Speaking,
    /// A track of the set plays.
    Playing,
}

impl From<CorePhase> for DjPhase {
    fn from(phase: CorePhase) -> Self {
        match phase {
            CorePhase::Idle => Self::Idle,
            CorePhase::Preparing => Self::Preparing,
            CorePhase::Speaking => Self::Speaking,
            CorePhase::Playing => Self::Playing,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DjVibe {
    Auto,
    Energia,
    Notturno,
    Classici,
    Scoperta,
    Focus,
}

impl From<CoreVibe> for DjVibe {
    fn from(vibe: CoreVibe) -> Self {
        match vibe {
            CoreVibe::Auto => Self::Auto,
            CoreVibe::Energia => Self::Energia,
            CoreVibe::Notturno => Self::Notturno,
            CoreVibe::Classici => Self::Classici,
            CoreVibe::Scoperta => Self::Scoperta,
            CoreVibe::Focus => Self::Focus,
        }
    }
}

impl From<DjVibe> for CoreVibe {
    fn from(vibe: DjVibe) -> Self {
        match vibe {
            DjVibe::Auto => Self::Auto,
            DjVibe::Energia => Self::Energia,
            DjVibe::Notturno => Self::Notturno,
            DjVibe::Classici => Self::Classici,
            DjVibe::Scoperta => Self::Scoperta,
            DjVibe::Focus => Self::Focus,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DjVoice {
    Diego,
    Isabella,
    Giuseppe,
}

impl From<CoreVoice> for DjVoice {
    fn from(voice: CoreVoice) -> Self {
        match voice {
            CoreVoice::Diego => Self::Diego,
            CoreVoice::Isabella => Self::Isabella,
            CoreVoice::Giuseppe => Self::Giuseppe,
        }
    }
}

impl From<DjVoice> for CoreVoice {
    fn from(voice: DjVoice) -> Self {
        match voice {
            DjVoice::Diego => Self::Diego,
            DjVoice::Isabella => Self::Isabella,
            DjVoice::Giuseppe => Self::Giuseppe,
        }
    }
}

/// A vibe the person can pick, with its name.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DjVibeOption {
    pub vibe: DjVibe,
    pub label: String,
}

/// A voice the person can pick, with its name.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DjVoiceOption {
    pub voice: DjVoice,
    pub label: String,
}

/// The DJ at one publication.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DjSnapshot {
    /// The core's DJ version: it grows with every change of the DJ.
    pub version: u64,
    pub phase: DjPhase,
    /// Anything but `Idle`: the DJ is on.
    pub active: bool,
    /// What the person picked; `Auto` stays `Auto` here.
    pub vibe: DjVibe,
    /// What `Auto` resolved to (the picked vibe otherwise).
    pub effective_vibe: DjVibe,
    pub vibe_label: String,
    pub effective_vibe_label: String,
    pub voice: DjVoice,
    pub voice_label: String,
    pub muted: bool,
    /// The DJ's words of the moment: live subtitles while it speaks, the last line after.
    pub caption: Option<String>,
    /// The set, in playing order.
    pub tracks: Vec<TrackItem>,
    pub set_number: u32,
    pub played_in_set: u32,
    /// The playing track, when it is one of the set.
    pub current: Option<TrackItem>,
    /// Its position in `tracks`.
    pub current_index: Option<u32>,
    /// The track on the stage: the one on air, else the set's first.
    pub stage: Option<TrackItem>,
    /// The cover that lights the stage: the stage track's, else the playing track's.
    pub backdrop_cover_url: Option<String>,
    /// Why the set could not be prepared, worded for the person; the music is not stopped by it.
    pub error: Option<String>,
    /// What became of the last request («Chiedi al DJ»), worded; `None` when nothing was asked.
    pub ask_line: Option<String>,
    /// The request is being searched: the field waits.
    pub asking: bool,
    /// «DJ in onda», «PREPARO IL SET»: the stage's mono kicker.
    pub kicker: String,
    /// «DJ · Diego sta parlando»: who speaks, from the real phase.
    pub speaker: String,
    /// «Ora in onda · 2 di 5», or «A seguire» before the set plays.
    pub stage_label: String,
    /// «Set 2 · Brano 1 di 5», or «SET 2 · 5 BRANI» before the set plays.
    pub set_line: String,
    /// «Vibe Auto · Voce Diego»: what a start will use.
    pub idle_summary: String,
}

impl DjSnapshot {
    /// `view` with `playing`, the track that plays now (the queue's current entry while the playback is
    /// active), which decides which track of the set is on air.
    pub fn of(version: u64, view: &DjView, playing: Option<&Track>) -> Self {
        let set = &view.set_tracks;
        let current_index = playing.and_then(|track| set.iter().position(|item| item.id == track.id));
        let on_air = current_index.and_then(|index| set.get(index));
        let stage = on_air.or_else(|| set.first());
        let backdrop_cover_url = stage.or(playing).and_then(|track| track.cover_url.clone());
        Self {
            version,
            phase: view.phase.into(),
            active: view.is_active(),
            vibe: view.vibe.into(),
            effective_vibe: view.effective_vibe.into(),
            vibe_label: view.vibe.label().to_owned(),
            effective_vibe_label: view.effective_vibe.label().to_owned(),
            voice: view.voice.into(),
            voice_label: view.voice.label().to_owned(),
            muted: view.muted,
            caption: view.caption.clone().filter(|text| !text.trim().is_empty()),
            tracks: set.iter().map(TrackItem::of).collect(),
            set_number: view.set_number,
            played_in_set: count(view.tracks_played_in_set),
            current: on_air.map(TrackItem::of),
            current_index: current_index.map(count),
            stage: stage.map(TrackItem::of),
            backdrop_cover_url,
            error: view
                .error
                .as_ref()
                .map(|err| format!("Non riesco a preparare il set ({err}). Riprova tra poco.")),
            ask_line: view.ask.as_ref().map(ask_line),
            asking: view.ask.as_ref().is_some_and(|ask| ask.state == DjAskState::Searching),
            kicker: kicker(view.phase).to_owned(),
            speaker: speaker(view.voice, view.phase, view.muted),
            stage_label: stage_label(current_index, set.len()),
            set_line: set_line(view.set_number, current_index, set.len()),
            idle_summary: format!("Vibe {} · Voce {}", view.vibe.label(), view.voice.label()),
        }
    }
}

/// What became of a request, as the desktop's `dj_page::ask_line` words it.
fn ask_line(ask: &DjAsk) -> String {
    let text = &ask.text;
    match &ask.state {
        DjAskState::Searching => format!("Cerco «{text}»: intanto la musica continua."),
        DjAskState::Playing => format!("In onda la tua richiesta: «{text}»."),
        DjAskState::NotFound => {
            format!("Per «{text}» non ho trovato niente. Prova con un artista o un genere.")
        }
        DjAskState::Failed(err) => format!("Non riesco a cercare «{text}» ({err}). Riprova tra poco."),
    }
}

/// The stage's mono kicker for the phase.
fn kicker(phase: CorePhase) -> &'static str {
    match phase {
        CorePhase::Idle => "DJ in pausa",
        CorePhase::Preparing => "Preparo il set",
        CorePhase::Speaking => "DJ in onda",
        CorePhase::Playing => "In riproduzione",
    }
}

/// The small label over the caption: who speaks, from the real phase.
fn speaker(voice: CoreVoice, phase: CorePhase, muted: bool) -> String {
    let who = voice.label();
    match phase {
        CorePhase::Speaking => format!("DJ · {who} sta parlando"),
        CorePhase::Preparing => format!("DJ · {who} prepara il set"),
        CorePhase::Playing if muted => "DJ · Voce disattivata".to_owned(),
        CorePhase::Playing | CorePhase::Idle => "DJ · Ultimo intervento".to_owned(),
    }
}

fn stage_label(index: Option<usize>, count: usize) -> String {
    match index {
        Some(ix) => format!("Ora in onda · {} di {count}", ix + 1),
        None => "A seguire".to_owned(),
    }
}

fn set_line(set_number: u32, index: Option<usize>, count: usize) -> String {
    let set = set_number.max(1);
    match index {
        Some(ix) => format!("Set {set} · Brano {} di {count}", ix + 1),
        None => format!("Set {set} · {count} brani"),
    }
}

/// The six vibes in the order of the picker, with their names.
pub(crate) fn vibes() -> Vec<DjVibeOption> {
    CoreVibe::ALL
        .iter()
        .map(|vibe| DjVibeOption { vibe: (*vibe).into(), label: vibe.label().to_owned() })
        .collect()
}

/// The three voices in the order of the picker, with their names.
pub(crate) fn voices() -> Vec<DjVoiceOption> {
    CoreVoice::ALL
        .iter()
        .map(|voice| DjVoiceOption { voice: (*voice).into(), label: voice.label().to_owned() })
        .collect()
}

/// What the DJ stage's controls ask of the core.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DjAction {
    /// «Avvia il DJ».
    Start,
    /// Stop: the DJ goes quiet and the music stays as it is.
    Stop,
    /// A vibe: it starts a new set in it.
    SwitchVibe {
        vibe: DjVibe,
    },
    SetVoice {
        voice: DjVoice,
    },
    /// Mute or unmute the DJ's voice (the music is not muted).
    ToggleMute,
    /// «Cambia set».
    NextSet,
    /// «Chiedi al DJ»: a genre, an artist, a mood, in the person's words. The core ignores a blank one.
    Ask {
        text: String,
    },
}

impl DjAction {
    pub(crate) fn command(self) -> DjCmd {
        match self {
            Self::Start => DjCmd::Start,
            Self::Stop => DjCmd::Stop,
            Self::SwitchVibe { vibe } => DjCmd::SwitchVibe(Some(vibe.into())),
            Self::SetVoice { voice } => DjCmd::SetVoice(voice.into()),
            Self::ToggleMute => DjCmd::ToggleMute,
            Self::NextSet => DjCmd::NextSet,
            Self::Ask { text } => DjCmd::Ask(text),
        }
    }
}

/// The track of the queue that plays or is paused, if any: the one the stage follows.
pub(crate) fn playing(playback: &PlaybackView) -> Option<&Track> {
    playback.queue.current().filter(|_| playback.is_active())
}

/// A tap on track `index` of the set: it plays (the set replaces the queue), or toggles if it is the one
/// playing. `None` for a position outside the set.
pub(crate) fn play_command(set: &Arc<[Track]>, index: usize, playing: Option<&Track>) -> Option<Command> {
    let track = set.get(index)?;
    Some(Command::Playback(if playing.is_some_and(|now| now.id == track.id) {
        PlaybackCmd::Toggle
    } else {
        PlaybackCmd::Play { tracks: Arc::clone(set), start: index }
    }))
}

/// The name of the playlist «Salva come playlist» makes of the set.
pub(crate) fn playlist_name(view: &DjView) -> String {
    format!("Psytify DJ · {} #{}", view.effective_vibe.label(), view.set_number.max(1))
}

#[cfg(test)]
mod tests {
    use psytify_core::error::AppError;

    use super::*;
    use crate::test_support::track;

    fn view_with(set: &[Track], phase: CorePhase) -> DjView {
        DjView {
            phase,
            vibe: CoreVibe::Auto,
            effective_vibe: CoreVibe::Notturno,
            voice: CoreVoice::Isabella,
            set_tracks: set.to_vec().into(),
            set_number: 2,
            ..DjView::default()
        }
    }

    #[test]
    fn a_request_reaches_the_core_and_its_outcome_is_worded() {
        assert!(
            matches!(DjAction::Ask { text: "jazz".into() }.command(), DjCmd::Ask(text) if text == "jazz")
        );
        let asked = |state| {
            let view = DjView { ask: Some(DjAsk { text: "jazz".into(), state }), ..DjView::default() };
            DjSnapshot::of(1, &view, None)
        };
        let searching = asked(DjAskState::Searching);
        assert!(searching.asking);
        assert!(searching.ask_line.is_some_and(|line| line.contains("«jazz»")));
        let missing = asked(DjAskState::NotFound);
        assert!(!missing.asking && missing.ask_line.is_some());
        assert_eq!(DjSnapshot::of(1, &DjView::default(), None).ask_line, None);
    }

    #[test]
    fn an_idle_dj_is_an_empty_hero_with_what_a_start_will_use() {
        let snapshot = DjSnapshot::of(1, &DjView::default(), None);
        assert_eq!(snapshot.phase, DjPhase::Idle);
        assert!(!snapshot.active);
        assert!(snapshot.tracks.is_empty() && snapshot.stage.is_none() && snapshot.current.is_none());
        assert_eq!(snapshot.kicker, "DJ in pausa");
        assert_eq!(snapshot.idle_summary, "Vibe Auto · Voce Diego");
        // The empty set never says «nessun brano».
        assert_eq!(snapshot.set_line, "Set 1 · 0 brani");
        assert_eq!(snapshot.stage_label, "A seguire");
        assert_eq!(snapshot.backdrop_cover_url, None);
    }

    #[test]
    fn the_track_on_air_is_the_playing_one_when_it_is_in_the_set() {
        let set: Vec<Track> = (1..=5).map(track).collect();
        let mut view = view_with(&set, CorePhase::Speaking);
        view.caption = Some("  Buonasera, si parte con Track 1.  ".into());
        view.tracks_played_in_set = 2;
        let snapshot = DjSnapshot::of(7, &view, Some(&set[2]));
        assert_eq!((snapshot.version, snapshot.phase), (7, DjPhase::Speaking));
        assert!(snapshot.active);
        assert_eq!(snapshot.current_index, Some(2));
        assert_eq!(snapshot.current.as_ref().map(|t| t.title.as_str()), Some("Track 3"));
        assert_eq!(snapshot.stage, snapshot.current);
        assert_eq!(snapshot.backdrop_cover_url, set[2].cover_url);
        assert_eq!(snapshot.stage_label, "Ora in onda · 3 di 5");
        assert_eq!(snapshot.set_line, "Set 2 · Brano 3 di 5");
        assert_eq!(snapshot.speaker, "DJ · Isabella sta parlando");
        assert_eq!(snapshot.kicker, "DJ in onda");
        assert_eq!(snapshot.played_in_set, 2);
        assert_eq!(snapshot.tracks.len(), 5);
        // The caption is the DJ's words as they are, only a blank one goes.
        assert!(snapshot.caption.is_some());
        assert_eq!((snapshot.vibe, snapshot.effective_vibe), (DjVibe::Auto, DjVibe::Notturno));
        assert_eq!(
            (snapshot.vibe_label.as_str(), snapshot.effective_vibe_label.as_str()),
            ("Auto", "Notturno")
        );
        assert_eq!((snapshot.voice, snapshot.voice_label.as_str()), (DjVoice::Isabella, "Isabella"));
    }

    #[test]
    fn a_track_outside_the_set_leaves_the_stage_on_the_sets_first() {
        let set: Vec<Track> = (1..=3).map(track).collect();
        let view = view_with(&set, CorePhase::Playing);
        let elsewhere = track(40);
        let snapshot = DjSnapshot::of(1, &view, Some(&elsewhere));
        assert_eq!((snapshot.current_index, snapshot.current), (None, None));
        assert_eq!(snapshot.stage.as_ref().map(|t| t.title.as_str()), Some("Track 1"));
        assert_eq!(snapshot.stage_label, "A seguire");
        assert_eq!(snapshot.set_line, "Set 2 · 3 brani");
        // Nothing in the set and something else playing: its cover lights the stage.
        let empty = DjSnapshot::of(1, &DjView::default(), Some(&elsewhere));
        assert_eq!(empty.backdrop_cover_url, elsewhere.cover_url);
        assert!(empty.stage.is_none());
    }

    #[test]
    fn the_speaker_follows_the_real_phase_and_the_mute() {
        let set = [track(1)];
        let mut view = view_with(&set, CorePhase::Preparing);
        assert_eq!(DjSnapshot::of(1, &view, None).speaker, "DJ · Isabella prepara il set");
        assert_eq!(DjSnapshot::of(1, &view, None).kicker, "Preparo il set");
        view.phase = CorePhase::Playing;
        assert_eq!(DjSnapshot::of(1, &view, None).speaker, "DJ · Ultimo intervento");
        view.muted = true;
        let muted = DjSnapshot::of(1, &view, None);
        assert_eq!(muted.speaker, "DJ · Voce disattivata");
        assert!(muted.muted);
        assert_eq!(muted.kicker, "In riproduzione");
    }

    #[test]
    fn an_error_is_one_calm_line_and_a_blank_caption_is_none() {
        let mut view = view_with(&[], CorePhase::Idle);
        view.error = Some(AppError::Network);
        view.caption = Some("   ".into());
        let snapshot = DjSnapshot::of(1, &view, None);
        assert_eq!(
            snapshot.error.as_deref(),
            Some(
                "Non riesco a preparare il set (Server non raggiungibile. Controlla la connessione.). Riprova tra poco."
            )
        );
        assert_eq!(snapshot.caption, None);
    }

    #[test]
    fn the_pickers_list_every_vibe_and_voice_in_order() {
        let vibes: Vec<_> = vibes().into_iter().map(|option| option.label).collect();
        assert_eq!(vibes, ["Auto", "Energia", "Notturno", "Classici", "Scoperta", "Focus"]);
        let voices: Vec<_> = voices().into_iter().map(|option| option.label).collect();
        assert_eq!(voices, ["Diego", "Isabella", "Giuseppe"]);
        // The two enums are the core's, one to one.
        for vibe in CoreVibe::ALL {
            assert_eq!(CoreVibe::from(DjVibe::from(vibe)), vibe);
        }
        for voice in CoreVoice::ALL {
            assert_eq!(CoreVoice::from(DjVoice::from(voice)), voice);
        }
    }

    #[test]
    fn each_action_is_the_core_command_of_the_same_name() {
        assert!(matches!(DjAction::Start.command(), DjCmd::Start));
        assert!(matches!(DjAction::Stop.command(), DjCmd::Stop));
        assert!(matches!(DjAction::ToggleMute.command(), DjCmd::ToggleMute));
        assert!(matches!(DjAction::NextSet.command(), DjCmd::NextSet));
        assert!(matches!(
            DjAction::SwitchVibe { vibe: DjVibe::Focus }.command(),
            DjCmd::SwitchVibe(Some(CoreVibe::Focus))
        ));
        assert!(matches!(
            DjAction::SetVoice { voice: DjVoice::Giuseppe }.command(),
            DjCmd::SetVoice(CoreVoice::Giuseppe)
        ));
    }

    #[test]
    fn a_tap_on_the_set_plays_it_from_there_or_toggles_the_playing_track() {
        let set: Arc<[Track]> = (1..=4).map(track).collect::<Vec<_>>().into();
        let Some(Command::Playback(PlaybackCmd::Play { tracks, start })) = play_command(&set, 2, None) else {
            panic!("a tap on a track outside the playback plays the set from it");
        };
        assert_eq!((tracks.len(), start), (4, 2));
        let toggled = play_command(&set, 1, Some(&set[1]));
        assert!(matches!(toggled, Some(Command::Playback(PlaybackCmd::Toggle))));
        assert!(play_command(&set, 9, None).is_none());
    }

    #[test]
    fn the_saved_set_is_named_after_its_vibe_and_number() {
        let mut view = view_with(&[], CorePhase::Playing);
        assert_eq!(playlist_name(&view), "Psytify DJ · Notturno #2");
        view.set_number = 0;
        assert_eq!(playlist_name(&view), "Psytify DJ · Notturno #1");
    }
}
