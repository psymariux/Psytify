//! Settings: a list of categories (icon, name, a one-line summary of what is set), each opening its own
//! page with «back» (`Page::Settings(Some(section))`, so the history's Back and Forward work too): Aspetto,
//! Riproduzione, Suono, Fonti, Download, Account, Sistema, Informazioni. A category's page has groups of rows with
//! the name and the explanation on the left and the control on the right (`SettingRow`), a separator between
//! one group and the next.
//!
//! Each choice is a command to the core that already existed: quality and autoplay, sleep
//! timer and equaliser are `PlaybackCmd`; download quality and folder and updates are
//! `DownloadsCmd`; signing out is `SocialCmd::SignOut`; Discord and the server are among the core's fields
//! that the frontend writes with `SettingsCmd::Store`; the light and the house (`crate::world`) and motion are preferences of this
//! interface (`SettingsCmd::SaveUiPrefs`, key [`MOTION_KEY`]: follow the system, reduced or full) and
//! applies at once to the sprite store; when following the system, the core listens to what it asks
//! (`SettingsCmd::WatchSystemMotion`, `SettingsView::system_motion`) and [`follow_motion`] applies it live. What the
//! desktop cannot do yet is not there (neither off nor grey): the video on the video tab, the shortcut list.
//! On the Account page, once signed in, there is the profile: username and name
//! (`SocialCmd::SaveProfile`; the core's notice says if a name is taken or too short),
//! «Condividi cosa ascolti» and «Il tuo profilo»; without sign-in, «Accedi».
//!
//! *Fonti* selects the search catalog source (`CatalogSource`, Spotify by default) and connects the
//! listener's Spotify library (`SpotifyCmd`): one click opens Spotify's login window and captures
//! `sp_dc` automatically, with manual cookie paste as fallback.
//!
//! The page keeps a mirror of the values it shows ([`Mirror`]) and the texts ready: it rebuilds them only when
//! a value really changes, and only then does it redraw (the summaries too). The list is GPUI's `list`
//! (`page_list`): the header is item 0, the plan's rows ([`plan`]) come after.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, BorrowAppContext, ClickEvent, Context, Entity, EventEmitter, IntoElement,
    ListState, ParentElement, Render, SharedString, Styled, Subscription, Window, div, list,
};
use psytify_core::api::{DownloadQuality, Quality, base_host};
use psytify_core::catalog::Load;
use psytify_core::command::{
    DownloadsCmd, PlaybackCmd, SettingsCmd, SleepChoice, SocialCmd, SpotifyCmd, UpdateCheck,
};
use psytify_core::config::{self, CoreConfig, DEFAULT_DISCORD_APP_ID};
use psytify_core::discord::DiscordStatus;
use psytify_core::player::eq::{self, PRESETS};
use psytify_core::snapshot::{
    Account, Snapshot, SocialView, SpotifyLibrary, SpotifyStatus, SpotifyView, UpdateView,
};
use psytify_core::system_motion::{Reason, SystemMotion};
use psytify_design::identity::lacquer::PAGE;
use psytify_design::identity::world::{Light, WORLDS};
use psytify_design::tokens::color::TEXT_TERTIARY;
use psytify_design::tokens::size::{CONTROL_H_LARGE, MENU_W};
use psytify_design::tokens::space::{SPACE_3, SPACE_4, SPACE_5, SPACE_6};
use psytify_design::tokens::type_::{TYPE_BODY, TYPE_META};
use serde_json::{Map, Value};

use super::page_frame::PageFrame;
use super::page_list::{ending, new_list, set_rows, to_top};
use super::playlist_dialog::DialogRequest;
use super::stage_face::Face;
use super::update_banner::{Place, UpdateControl, update_line};
use super::{Page, PageEvent};
use crate::components::badge::{Badge, BadgeKind};
use crate::components::button::Button;
use crate::components::frame::Frame;
use crate::components::indicators::{DownloadSteps, LoadingIndicator};
use crate::components::search_field::SearchField;
use crate::components::section::PageTitle;
use crate::components::select::Select;
use crate::components::setting_row::{SettingCategory, SettingRow, setting_gap, shortcut_row};
use crate::components::slider::SliderBank;
use crate::components::swatches::{Swatch, Swatches};
use crate::components::toggle::Toggle;
use crate::core_model::{Changed, CoreModel};
use crate::format;
use crate::md::anim::MotionClock;
use crate::md::icons::{self, Glyph};
use crate::notices::Notice;
use crate::theme::{DisplayText as _, TypeStyle, col, dp, md};
use crate::world::LIGHTS;
use crate::zoom::ZoomPref;

/// The key of the «Riduci il movimento» preference in `config.json` (among the frontends' keys):
/// `"system"`, `"reduce"` or `"full"`.
pub const MOTION_KEY: &str = "motion";

/// The key of step 6.5 (a switch): `true` means «Ridotto». It is still read, and the first
/// new choice removes it.
pub const LEGACY_REDUCE_MOTION_KEY: &str = "reduce_motion";

/// «Riduci il movimento»: full (the default, «Completo»), always reduced, or follows the system. Nothing saved is
/// full: a person who chose «Segui il sistema» or «Ridotto» keeps that choice (the key is only written by the
/// choice itself), a new config has none and gets every animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionPref {
    System,
    Reduce,
    #[default]
    Full,
}

impl MotionPref {
    /// In the menu order.
    const ALL: [Self; 3] = [Self::System, Self::Reduce, Self::Full];

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Reduce => "reduce",
            Self::Full => "full",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::System => "Segui il sistema",
            Self::Reduce => "Ridotto",
            Self::Full => "Completo",
        }
    }

    /// The saved preference, read from the frontends' keys: the new key if it has a known value,
    /// else the old one (`reduce_motion: true` is «Ridotto»), else «Completo» (the default).
    pub fn read(ui: &Map<String, Value>) -> Self {
        let chosen = ui
            .get(MOTION_KEY)
            .and_then(Value::as_str)
            .and_then(|key| Self::ALL.into_iter().find(|pref| pref.key() == key));
        chosen.unwrap_or(if ui.get(LEGACY_REDUCE_MOTION_KEY).and_then(Value::as_bool) == Some(true) {
            Self::Reduce
        } else {
            Self::default()
        })
    }

    /// The keys to save for this choice: the new one, and the old one removed.
    fn prefs(self) -> Map<String, Value> {
        let mut prefs = Map::new();
        prefs.insert(MOTION_KEY.to_owned(), Value::String(self.key().to_owned()));
        prefs.insert(LEGACY_REDUCE_MOTION_KEY.to_owned(), Value::Null);
        prefs
    }
}

/// The reduced motion asked by the preference and the system (without the environment, which `MotionClock` adds
/// by itself): «Ridotto» always, «Completo» never, «Segui il sistema» when the system asks for it.
pub fn motion_reduced(pref: MotionPref, system: SystemMotion) -> bool {
    match pref {
        MotionPref::System => system.reduce(),
        MotionPref::Reduce => true,
        MotionPref::Full => false,
    }
}

/// The row's explanation: when following the system it says what the system asks right now.
fn motion_detail(pref: MotionPref, system: SystemMotion) -> &'static str {
    match pref {
        MotionPref::Full => {
            return "Tutte le animazioni: l'onda del player, i pannelli, i testi che scorrono e le transizioni.";
        }
        MotionPref::Reduce => {
            return "Gli sprite e l'onda restano fermi, il testo salta alla riga senza scorrere e il cursore non lampeggia; la riga di avanzamento scorre comunque.";
        }
        MotionPref::System => {}
    }
    match system.reason() {
        None => "Ora il sistema chiede movimento pieno.",
        Some(Reason::ReducedMotion) => "Ora il sistema chiede movimento ridotto (animazioni ridotte).",
        Some(Reason::PowerSaver) => "Ora il sistema chiede movimento ridotto (risparmio energetico).",
        Some(Reason::Both) => {
            "Ora il sistema chiede movimento ridotto (animazioni ridotte e risparmio energetico)."
        }
    }
}

/// Band frequencies, as read by whoever adjusts an equaliser (the same as in the phone layout).
const BAND_LABELS: [&str; eq::BANDS] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

/// The desktop shortcuts, in the order they are learned (`actions.rs`).
const SHORTCUTS: &[(&str, &[&str])] = &[
    ("Riproduci o metti in pausa", &["Spazio"]),
    ("Brano successivo e precedente", &["Ctrl →", "Ctrl ←"]),
    ("Cerca", &["Ctrl K"]),
    ("Coda e testo nel pannello laterale", &["Q", "T"]),
    ("Il brano a schermo intero", &["F"]),
    #[cfg(feature = "video")]
    ("Videoclip", &["V"]),
    ("Indietro e avanti fra le pagine", &["Alt ←", "Alt →"]),
    ("Riproduzione casuale e ripetizione", &["Ctrl S", "Ctrl R"]),
    ("Impostazioni", &["Ctrl ,"]),
    ("Ingrandisci, riduci, dimensione automatica", &["Ctrl =", "Ctrl -", "Ctrl 0"]),
    ("Barra laterale aperta o compatta", &["Ctrl B"]),
    ("Passa da un controllo all'altro", &["Tab", "Maiusc Tab"]),
    ("Chiude menu, finestre e la vista immersiva", &["Esc"]),
    ("Esci da Psytify", &["Ctrl Q"]),
];

/// Credits and rights: title and text.
const CREDITS: [(&str, &str); 2] =
    [("Autore", "PsyMariux"), ("Licenza", "GNU Affero General Public License v3.0 (AGPL-3.0-only)")];

/// The categories of Settings, in the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Appearance,
    Playback,
    Sound,
    /// Where else the music can come from: the listener's Spotify library, a link.
    Sources,
    Downloads,
    Account,
    /// The window and the system: tray, Discord, server, updates, shortcuts.
    System,
    About,
}

impl Section {
    pub const ALL: [Self; 8] = [
        Self::Appearance,
        Self::Playback,
        Self::Sound,
        Self::Sources,
        Self::Downloads,
        Self::Account,
        Self::System,
        Self::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Aspetto",
            Self::Playback => "Riproduzione",
            Self::Sound => "Suono",
            Self::Sources => "Fonti",
            Self::Downloads => "Download",
            Self::Account => "Account",
            Self::System => "Sistema",
            Self::About => "Informazioni",
        }
    }

    fn icon(self) -> Glyph {
        match self {
            Self::Appearance => icons::PALETTE,
            Self::Playback => icons::PLAY_CIRCLE,
            Self::Sound => icons::TUNE,
            Self::Sources => icons::LIBRARY_MUSIC,
            Self::Downloads => icons::DOWNLOAD_FOR_OFFLINE,
            Self::Account => icons::PERSON,
            Self::System => icons::SETTINGS,
            Self::About => icons::INFO,
        }
    }

    /// The name on the command line, after `settings-` (`--page settings-appearance`).
    pub fn from_arg(name: &str) -> Option<Self> {
        Some(match name {
            "appearance" => Self::Appearance,
            "playback" => Self::Playback,
            "sound" => Self::Sound,
            "sources" => Self::Sources,
            "downloads" => Self::Downloads,
            "account" => Self::Account,
            "system" => Self::System,
            "about" => Self::About,
            _ => return None,
        })
    }

    fn ix(self) -> usize {
        Self::ALL.iter().position(|section| *section == self).unwrap_or(0)
    }
}

/// A list row after the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// A category in the list.
    Category(Section),
    Heading(&'static str),
    /// The separator between two groups.
    Gap,
    Quality,
    Autoplay,
    VideoInsteadOfLyrics,
    /// What the full screen's picture is.
    StageFace,
    Sleep,
    ClickSound,
    CloseToTray,
    Zoom,
    Light,
    House,
    ReduceMotion,
    EqEnabled,
    EqAuto,
    EqPreset,
    EqBands,
    /// Choice of song/catalog search source (Spotify by default, or the Psytify server catalog).
    CatalogSource,
    /// What connecting Spotify gives, before the steps.
    Spotify,
    /// One-click Spotify login window, plus manual `sp_dc` cookie paste fallback.
    SpotifyLogin,
    SpotifyCookie,
    SpotifyWait,
    /// Who is connected, and what was found.
    SpotifyAccount,
    SpotifyLibrary,
    /// A playlist from the link of a streaming service.
    ImportLink,
    DownloadQuality,
    Folder,
    Space,
    Account,
    /// «Il tuo profilo», with «Apri».
    OwnProfile,
    Handle,
    Name,
    SaveProfile,
    ShareActivity,
    Discord,
    DiscordId,
    About,
    Server,
    Update,
    Shortcut(usize),
    Credit(usize),
}

/// The rows of the category list (`None`) or of a category, in display order. Pure.
fn plan(section: Option<Section>, profile: ProfileForm, spotify: &SpotifyShown) -> Vec<Row> {
    let Some(section) = section else { return Section::ALL.iter().copied().map(Row::Category).collect() };
    match section {
        Section::Appearance => vec![
            Row::Heading("Interfaccia"),
            Row::Light,
            Row::House,
            Row::Gap,
            Row::Heading("Movimento"),
            Row::ReduceMotion,
            Row::Gap,
            Row::Heading("Dimensioni"),
            Row::Zoom,
        ],
        Section::Playback => vec![
            Row::Heading("Qualità"),
            Row::Quality,
            Row::Gap,
            Row::Heading("Riproduzione"),
            Row::Autoplay,
            Row::VideoInsteadOfLyrics,
            Row::StageFace,
            Row::Sleep,
        ],
        Section::Sound => {
            vec![Row::Heading("Equalizzatore"), Row::EqEnabled, Row::EqAuto, Row::EqPreset, Row::EqBands]
        }
        Section::Sources => {
            let mut rows = vec![
                Row::Heading("Ricerca e catalogo"),
                Row::CatalogSource,
                Row::Gap,
                Row::Heading("Spotify"),
            ];
            rows.extend_from_slice(match spotify {
                SpotifyShown::Off => &[Row::Spotify, Row::SpotifyLogin, Row::SpotifyCookie][..],
                SpotifyShown::Waiting => &[Row::SpotifyWait],
                SpotifyShown::On { .. } => &[Row::SpotifyAccount, Row::SpotifyLibrary],
            });
            rows.extend([Row::Gap, Row::Heading("Da un link"), Row::ImportLink]);
            rows
        }
        Section::Downloads => {
            vec![Row::Heading("Download"), Row::DownloadQuality, Row::Folder, Row::Space]
        }
        Section::Account => {
            let mut rows = vec![Row::Heading("Account"), Row::Account];
            if profile != ProfileForm::None {
                if profile == ProfileForm::Saved {
                    rows.push(Row::OwnProfile);
                }
                rows.extend([Row::Gap, Row::Heading("Profilo"), Row::Handle, Row::Name, Row::SaveProfile]);
                if profile == ProfileForm::Saved {
                    rows.push(Row::ShareActivity);
                }
            }
            rows
        }
        Section::System => {
            let mut rows = vec![Row::Heading("Finestra"), Row::CloseToTray, Row::ClickSound];
            rows.extend([
                Row::Gap,
                Row::Heading("Discord"),
                Row::Discord,
                Row::DiscordId,
                Row::Gap,
                Row::Heading("Server e aggiornamenti"),
                Row::Server,
                Row::Update,
                Row::Gap,
            ]);
            rows.push(Row::Heading("Scorciatoie"));
            rows.extend((0..SHORTCUTS.len()).map(Row::Shortcut));
            rows
        }
        Section::About => {
            let mut rows = vec![Row::About, Row::Gap, Row::Heading("Crediti")];
            rows.extend((0..CREDITS.len()).map(Row::Credit));
            rows
        }
    }
}

/// Spotify's web player, where the listener copies their `sp_dc` cookie.
const SPOTIFY_WEB: &str = "https://open.spotify.com";

/// The Spotify account as the page shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum SpotifyShown {
    #[default]
    Off,
    /// Exchanging the cookie for a web-player token.
    Waiting,
    On {
        name: String,
        library: LibraryShown,
    },
}

/// What was found on Spotify.
#[derive(Clone, Debug, PartialEq, Eq)]
enum LibraryShown {
    Reading,
    Failed(String),
    /// «4 playlist · 12 album · 132 brani che ti piacciono».
    Found(String),
}

impl SpotifyShown {
    fn of(view: &SpotifyView) -> Self {
        match view.status {
            SpotifyStatus::Off => Self::Off,
            SpotifyStatus::Waiting => Self::Waiting,
            SpotifyStatus::On => Self::On {
                name: view.account.as_ref().map(|account| account.name.clone()).unwrap_or_default(),
                library: match &view.library {
                    Load::Idle | Load::Loading => LibraryShown::Reading,
                    Load::Failed(err) => LibraryShown::Failed(err.to_string()),
                    Load::Ready(library) => LibraryShown::Found(found(library)),
                },
            },
        }
    }
}

/// What there is of the listener on Spotify, in a line. Pure.
fn found(library: &SpotifyLibrary) -> String {
    let playlists = library.playlists.iter().filter(|set| set.open).count();
    let liked = match library.liked {
        1 => "1 brano che ti piace".to_owned(),
        liked => format!("{liked} brani che ti piacciono"),
    };
    format!("{playlists} playlist · {} album · {liked}", library.albums.len())
}

/// The profile form on the Account page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ProfileForm {
    /// Without sign-in: no form.
    #[default]
    None,
    /// Signed in, username still to choose: only the fields and «Salva».
    New,
    /// With the profile: also «Il tuo profilo» and «Condividi cosa ascolti».
    Saved,
}

/// The saved profile, as the form fills it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SavedProfile {
    handle: String,
    name: String,
    share: bool,
}

/// The account state as the row shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum AccountShown {
    Unavailable,
    SignedOut,
    Working,
    /// «Nome · @utente · amministratore».
    SignedIn(String),
}

impl AccountShown {
    fn of(account: &Account) -> Self {
        match account {
            Account::Unavailable => Self::Unavailable,
            Account::SignedOut => Self::SignedOut,
            Account::Working => Self::Working,
            Account::SignedIn(me) => {
                let role = if me.admin { " · amministratore" } else { "" };
                Self::SignedIn(match &me.profile {
                    Some(profile) => format!("{} · @{}{role}", profile.display_name, profile.handle),
                    None => format!("Nessun nome utente ancora{role}"),
                })
            }
        }
    }
}

/// The values the page shows, taken from the snapshot: if they do not change, the page does not redraw.
#[derive(Clone, Debug, PartialEq)]
struct Mirror {
    quality: Quality,
    autoplay: bool,
    /// «Videoclip al posto della copertina» (D-027; the config key keeps its first name, `video_instead_of_lyrics`).
    video_instead_of_lyrics: bool,
    /// What the full screen's picture is, by choice.
    face: Face,
    sleep: Option<SleepChoice>,
    eq: eq::Settings,
    auto_eq_gains: Option<[f32; eq::BANDS]>,
    download_quality: DownloadQuality,
    folder: std::path::PathBuf,
    saved: usize,
    used_bytes: u64,
    update: UpdateView,
    catalog_source: psytify_core::config::CatalogSource,
    spotify: SpotifyShown,
    account: AccountShown,
    profile_form: ProfileForm,
    profile: Option<SavedProfile>,
    profile_saving: bool,
    server: Option<String>,
    discord: bool,
    discord_id: String,
    discord_status: DiscordStatus,
    motion: MotionPref,
    system_motion: SystemMotion,
    zoom: ZoomPref,
    close_to_tray: bool,
    click_sound: bool,
    light: Light,
    /// Psytify's own world (index in `WORLDS`).
    house: usize,
}

impl Mirror {
    fn of(snapshot: &Snapshot, social: &SocialView, update: &UpdateView) -> Self {
        let config = &snapshot.settings.config;
        let profile = social.account.profile().map(|profile| SavedProfile {
            handle: profile.handle.clone(),
            name: profile.display_name.clone(),
            share: profile.share_activity,
        });
        let profile_form = match (&social.account, &profile) {
            (Account::SignedIn(_), Some(_)) => ProfileForm::Saved,
            (Account::SignedIn(_), None) => ProfileForm::New,
            _ => ProfileForm::None,
        };
        Self {
            quality: snapshot.playback.quality,
            autoplay: snapshot.playback.autoplay,
            video_instead_of_lyrics: config.video_instead_of_lyrics,
            face: Face::saved(&snapshot.settings.ui),
            sleep: snapshot.playback.sleep.map(|timer| timer.choice),
            eq: snapshot.playback.equalizer,
            auto_eq_gains: snapshot.playback.auto_eq_gains,
            download_quality: snapshot.downloads.quality,
            folder: snapshot.downloads.folder.clone(),
            saved: snapshot.downloads.saved.len(),
            used_bytes: snapshot.downloads.used_bytes,
            update: update.clone(),
            catalog_source: config.catalog_source,
            spotify: SpotifyShown::of(&snapshot.spotify),
            account: AccountShown::of(&social.account),
            profile_form,
            profile,
            profile_saving: social.profile_saving,
            server: config.server.clone(),
            discord: config.discord_presence,
            discord_id: config.discord_app_id.trim().to_owned(),
            discord_status: snapshot.settings.discord.clone(),
            motion: MotionPref::read(&snapshot.settings.ui),
            system_motion: snapshot.settings.system_motion,
            zoom: ZoomPref::read(&snapshot.settings.ui),
            close_to_tray: crate::life::close_to_tray(&snapshot.settings.ui),
            click_sound: crate::life::click_sound(&snapshot.settings.ui),
            light: crate::world::saved_light(&snapshot.settings.ui),
            house: crate::world::saved_house(&snapshot.settings.ui),
        }
    }
}

/// A Discord Application ID is a snowflake: at most 20 digits.
const DISCORD_ID_MAX: usize = 20;

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// The field's placeholder: the build's app, or a hint when the build has none.
fn discord_hint() -> &'static str {
    if DEFAULT_DISCORD_APP_ID.is_empty() { "ID applicazione" } else { DEFAULT_DISCORD_APP_ID }
}

/// The Application ID in use: the one chosen here, else the build's.
fn discord_app_id(chosen: &str) -> &str {
    if chosen.is_empty() { DEFAULT_DISCORD_APP_ID } else { chosen }
}

/// The state line under the Discord switch. Pure.
fn discord_line(on: bool, chosen_id: &str, status: &DiscordStatus) -> String {
    if !on {
        return "Spento: il tuo profilo Discord non dice cosa ascolti.".to_owned();
    }
    let id = discord_app_id(chosen_id);
    if id.is_empty() {
        return "Discord non configurato · ID applicazione mancante".to_owned();
    }
    if !id.bytes().all(|b| b.is_ascii_digit()) {
        return "ID applicazione non valido: sono solo cifre".to_owned();
    }
    match status {
        DiscordStatus::Searching => "Mi collego a Discord…".to_owned(),
        DiscordStatus::NotRunning => "Discord non è aperto su questo computer".to_owned(),
        DiscordStatus::Connected(Some(user)) => format!("Connesso a Discord come {user}"),
        DiscordStatus::Connected(None) => "Connesso a Discord".to_owned(),
        DiscordStatus::Rejected => "Discord non riconosce questo ID applicazione".to_owned(),
    }
}

/// The sleep timer choices: «Spento» and then the core's.
fn sleep_options() -> Vec<SharedString> {
    std::iter::once(SharedString::from("Spento"))
        .chain(SleepChoice::ALL.iter().map(|choice| SharedString::from(choice.label())))
        .collect()
}

fn sleep_index(choice: Option<SleepChoice>) -> usize {
    choice
        .and_then(|choice| SleepChoice::ALL.iter().position(|known| *known == choice))
        .map_or(0, |ix| ix + 1)
}

/// The timer's notice.
fn sleep_notice(choice: Option<SleepChoice>) -> String {
    match choice {
        Some(choice) => format!("Timer di spegnimento: {}", choice.label().to_lowercase()),
        None => "Timer di spegnimento disattivato".to_owned(),
    }
}

/// The explanation of the listening quality.
/// What the full screen can show, with the clips on or off.
fn stage_faces(clips: bool) -> Vec<Face> {
    Face::ALL.into_iter().filter(|face| face.possible(clips)).collect()
}

fn quality_detail(quality: Quality) -> &'static str {
    match quality {
        Quality::Lossless => {
            "FLAC o WAV senza perdita da Internet Archive e altre fonti lossless compatibili. Se un brano non ce l'ha, suona la versione standard."
        }
        Quality::Standard => {
            "Versione compressa (m4a) da YouTube, più leggera. Se un brano non ce l'ha, suona la lossless."
        }
    }
}

/// «+3», «−6» or «0»: a band's gain in dB.
fn gain_label(gain: f32) -> String {
    if gain.abs() < 0.5 { "0".into() } else { format!("{gain:+.0}").replace('-', "−") }
}

/// The gain under the pointer: the slider's fraction (1 at the top), in steps of 0.5 dB.
fn band_gain(fraction: f32) -> f32 {
    let gain = -eq::MAX_GAIN_DB + fraction * 2.0 * eq::MAX_GAIN_DB;
    (gain * 2.0).round() / 2.0
}

/// The slider position for a gain.
fn band_fraction(gain: f32) -> f32 {
    ((gain + eq::MAX_GAIN_DB) / (2.0 * eq::MAX_GAIN_DB)).clamp(0.0, 1.0)
}

/// The preset that matches the bands, if there is one.
fn preset_index(gains: &[f32; eq::BANDS]) -> Option<usize> {
    PRESETS.iter().position(|(_, preset)| preset == gains)
}

/// Where the catalogue comes from (`host`, in use), and whether it is the default server or one chosen here (the
/// the texts of the listening quality).
fn server_detail(host: &str, chosen: bool) -> String {
    if chosen {
        format!("In uso: {host}, scelto da te. Vuoto torna al predefinito.")
    } else {
        format!("In uso: {host}, il predefinito. L'audio passa sempre da qui.")
    }
}

/// The host in use: the environment's (`PSYTIFY_API_URL`), the chosen one or the default.
fn host_in_use(server: Option<&str>) -> String {
    let url = config::api_url(server);
    base_host(&url).unwrap_or(url)
}

/// The texts already ready for drawing.
#[derive(Clone, Debug, Default)]
struct Texts {
    download_detail: SharedString,
    folder: SharedString,
    space: SharedString,
    update_detail: SharedString,
    server_detail: SharedString,
    discord_detail: SharedString,
    motion_detail: SharedString,
    band_values: Vec<f32>,
    band_texts: Vec<SharedString>,
    /// One line for each category, in `Section::ALL` order.
    summaries: Vec<SharedString>,
}

impl Texts {
    fn of(mirror: &Mirror) -> Self {
        let update: String = update_line(&mirror.update, Place::Settings)
            .map(|line| line.text.to_string())
            .unwrap_or_default();
        Self {
            download_detail: format!(
                "{}. Dal menu «Altro» di un brano («Scarica in…») si sceglie caso per caso. Un file con perdita \
                 non si migliora: se il brano non ha la qualità chiesta arriva quella più vicina.",
                mirror.download_quality.description()
            )
            .into(),
            folder: format!("I brani scaricati arrivano in {}.", mirror.folder.display()).into(),
            space: if mirror.saved == 0 {
                "Nessun brano sul dispositivo.".into()
            } else {
                format!("{} · {}, suonano anche senza rete.", format::tracks(mirror.saved), format::size(mirror.used_bytes))
                    .into()
            },
            update_detail: update.clone().into(),
            server_detail: server_detail(&host_in_use(mirror.server.as_deref()), mirror.server.is_some()).into(),
            discord_detail: discord_line(mirror.discord, &mirror.discord_id, &mirror.discord_status).into(),
            motion_detail: motion_detail(mirror.motion, mirror.system_motion).into(),
            band_values: displayed_gains(mirror).iter().copied().map(band_fraction).collect(),
            band_texts: displayed_gains(mirror)
                .iter()
                .map(|gain| SharedString::from(gain_label(*gain)))
                .collect(),
            summaries: Section::ALL.iter().map(|section| summary(*section, mirror, &update).into()).collect(),
        }
    }
}

/// Gains currently shown in the 10-band visualizer: live Automatico curve when active,
/// otherwise the user's manual gains.
fn displayed_gains(mirror: &Mirror) -> [f32; eq::BANDS] {
    if mirror.eq.enabled && mirror.eq.auto_eq {
        mirror.auto_eq_gains.unwrap_or([0.0; eq::BANDS])
    } else {
        mirror.eq.gains
    }
}

/// The one-line summary of what a category has set. Pure.
fn summary(section: Section, m: &Mirror, update: &str) -> String {
    match section {
        Section::Appearance => {
            let motion = match m.motion {
                MotionPref::System => "come il sistema",
                MotionPref::Reduce => "ridotto",
                MotionPref::Full => "completo",
            };
            format!(
                "{} · movimento {motion} · dimensione {}",
                crate::world::light_label(m.light),
                m.zoom.label().to_lowercase()
            )
        }
        Section::Playback => {
            let auto = if m.autoplay { "riproduzione automatica" } else { "si ferma a fine coda" };
            let mut line = format!("{} · {auto}", m.quality.label());
            if let Some(sleep) = m.sleep {
                line.push_str(&format!(" · timer {}", sleep.label().to_lowercase()));
            }
            line
        }
        Section::Sound => {
            if !m.eq.enabled {
                "Equalizzatore spento".to_owned()
            } else if m.eq.auto_eq {
                "Equalizzatore acceso · Automatico".to_owned()
            } else {
                let preset = preset_index(&m.eq.gains).and_then(|ix| PRESETS.get(ix)).map(|(name, _)| *name);
                format!("Equalizzatore acceso · {}", preset.unwrap_or("personalizzato"))
            }
        }
        Section::Sources => {
            let source = m.catalog_source.label();
            match &m.spotify {
                SpotifyShown::Off => format!("{source} · account Spotify non collegato"),
                SpotifyShown::Waiting => format!("{source} · in attesa di Spotify…"),
                SpotifyShown::On { name, library: LibraryShown::Found(found) } => {
                    format!("{source} · {name} · {found}")
                }
                SpotifyShown::On { name, .. } => format!("{source} · Spotify: {name}"),
            }
        }
        Section::Downloads => {
            let saved = if m.saved == 0 {
                "nessun brano sul dispositivo".to_owned()
            } else {
                format!("{} · {}", format::tracks(m.saved), format::size(m.used_bytes))
            };
            format!("{} · {saved}", m.download_quality.label())
        }
        Section::Account => match &m.account {
            AccountShown::Unavailable => "Accesso non configurato".to_owned(),
            AccountShown::SignedOut => "Non sei collegato · facoltativo".to_owned(),
            AccountShown::Working => "Accesso in corso…".to_owned(),
            AccountShown::SignedIn(who) => who.clone(),
        },
        Section::System => {
            let what = "Barra di sistema, Discord, server e scorciatoie";
            // Only an update to take is worth the line; otherwise what is inside.
            let offered = matches!(
                update_line(&m.update, Place::Settings).and_then(|line| line.control),
                Some(
                    UpdateControl::Download
                        | UpdateControl::Reveal
                        | UpdateControl::Steps(_)
                        | UpdateControl::Installing
                )
            );
            if offered { format!("{update} · {what}") } else { what.to_owned() }
        }
        Section::About => {
            format!(
                "Psytify {} · crediti",
                psytify_core::api::update::BUILD_TAG.unwrap_or(env!("CARGO_PKG_VERSION"))
            )
        }
    }
}

pub struct SettingsPage {
    core: Entity<CoreModel>,
    /// The category open, `None` on the list.
    section: Option<Section>,
    mirror: Mirror,
    texts: Texts,
    rows: Vec<Row>,
    list: ListState,
    frame: PageFrame,
    /// The server address field.
    server: Entity<SearchField>,
    /// The Discord Application ID field.
    discord_id: Entity<SearchField>,
    /// The `sp_dc` cookie of the listener's browser session on Spotify (masked).
    spotify_cookie: Entity<SearchField>,
    /// The profile fields: username and name.
    handle: Entity<SearchField>,
    name: Entity<SearchField>,
    quality_options: Vec<SharedString>,
    catalog_source_options: Vec<SharedString>,
    download_options: Vec<SharedString>,
    sleep_options: Vec<SharedString>,
    preset_options: Vec<SharedString>,
    motion_options: Vec<SharedString>,
    zoom_options: Vec<SharedString>,
    light_options: Vec<SharedString>,
    version: SharedString,
    _changes: Subscription,
}

impl EventEmitter<PageEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let changes =
            cx.subscribe(&core, |this, core, changed: &Changed, cx| this.refresh(&core, *changed, cx));
        let snapshot = core.read(cx).snapshot();
        let mirror = Mirror::of(&snapshot, &core.read(cx).social_view(), core.read(cx).update_view());
        let page = cx.entity().downgrade();
        let submit = page.clone();
        let server = cx.new(|cx| {
            SearchField::new("settings-server", config::default_api_url(), cx)
                .plain()
                .with_text(mirror.server.clone().unwrap_or_default())
                .on_submit(move |text, _, cx| {
                    let text = text.to_owned();
                    submit.update(cx, |page, cx| page.apply_server(&text, cx)).ok();
                })
        });
        let submit_id = page.clone();
        let discord_id = cx.new(|cx| {
            SearchField::new("settings-discord-id", discord_hint(), cx)
                .plain()
                .sanitize(digits)
                .max_chars(DISCORD_ID_MAX)
                .with_text(mirror.discord_id.clone())
                .on_submit(move |text, _, cx| {
                    let text = text.to_owned();
                    submit_id.update(cx, |page, cx| page.apply_discord_id(&text, cx)).ok();
                })
        });
        let submit_cookie = page.clone();
        let spotify_cookie = cx.new(|cx| {
            SearchField::new("settings-spotify-cookie", "Cookie sp_dc", cx)
                .masked()
                .max_chars(1024)
                .on_submit(move |_, _, cx| {
                    let page = submit_cookie.clone();
                    cx.defer(move |cx| {
                        page.update(cx, |page, cx| page.connect_spotify(cx)).ok();
                    });
                })
        });
        let saved = mirror.profile.clone().unwrap_or_default();
        let (save_handle, save_name) = (page.clone(), page.clone());
        let handle = cx.new(|cx| {
            SearchField::new("settings-handle", "nome_utente", cx)
                .plain()
                .large()
                .sanitize(super::people::handle_chars)
                .max_chars(super::people::HANDLE_MAX)
                .with_text(saved.handle.clone())
                .on_submit(move |_, _, cx| {
                    let page = save_handle.clone();
                    cx.defer(move |cx| {
                        page.update(cx, |page, cx| page.save_profile(None, cx)).ok();
                    });
                })
        });
        let name = cx.new(|cx| {
            SearchField::new("settings-name", "Il tuo nome", cx)
                .plain()
                .large()
                .sanitize(super::people::line_chars)
                .max_chars(super::people::NAME_MAX)
                .with_text(saved.name.clone())
                .on_submit(move |_, _, cx| {
                    let page = save_name.clone();
                    cx.defer(move |cx| {
                        page.update(cx, |page, cx| page.save_profile(None, cx)).ok();
                    });
                })
        });
        let rows = plan(None, mirror.profile_form, &mirror.spotify);
        let list = new_list(rows.len());
        let texts = Texts::of(&mirror);
        let _ = page;
        Self {
            core,
            section: None,
            texts,
            mirror,
            list,
            frame: PageFrame::default(),
            rows,
            server,
            discord_id,
            spotify_cookie,
            handle,
            name,
            quality_options: vec!["Lossless".into(), "Standard".into()],
            catalog_source_options: psytify_core::config::CatalogSource::ALL
                .iter()
                .map(|source| SharedString::from(source.label()))
                .collect(),
            download_options: DownloadQuality::ALL
                .iter()
                .map(|quality| SharedString::from(format!("{} · {}", quality.label(), quality.detail())))
                .collect(),
            sleep_options: sleep_options(),
            preset_options: PRESETS.iter().map(|(name, _)| SharedString::from(*name)).collect(),
            motion_options: MotionPref::ALL.iter().map(|pref| SharedString::from(pref.label())).collect(),
            zoom_options: ZoomPref::options()
                .into_iter()
                .map(|pref| SharedString::from(pref.label()))
                .collect(),
            light_options: LIGHTS
                .iter()
                .map(|light| SharedString::from(crate::world::light_label(*light)))
                .collect(),
            version: format!(
                "Versione {}",
                psytify_core::api::update::BUILD_TAG.unwrap_or(env!("CARGO_PKG_VERSION"))
            )
            .into(),
            _changes: changes,
        }
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, changed: Changed, cx: &mut Context<Self>) {
        if !(changed.playback || changed.downloads || changed.settings || changed.social || changed.spotify) {
            return;
        }
        let snapshot = core.read(cx).snapshot();
        let mirror = Mirror::of(&snapshot, &core.read(cx).social_view(), core.read(cx).update_view());
        self.take(mirror, cx);
    }

    /// Takes the new values; if something changed it rebuilds the texts and rows and redraws.
    fn take(&mut self, mirror: Mirror, cx: &mut Context<Self>) {
        if mirror == self.mirror {
            return;
        }
        if mirror.server != self.mirror.server {
            let text = mirror.server.clone().unwrap_or_default();
            self.server.update(cx, |field, cx| field.set_text(text, cx));
        }
        if mirror.discord_id != self.mirror.discord_id {
            let text = mirror.discord_id.clone();
            self.discord_id.update(cx, |field, cx| field.set_text(text, cx));
        }
        if mirror.profile != self.mirror.profile {
            // The saved profile (or the one that arrived with sign-in) fills the fields again.
            let saved = mirror.profile.clone().unwrap_or_default();
            self.handle.update(cx, |field, cx| field.set_text(saved.handle, cx));
            self.name.update(cx, |field, cx| field.set_text(saved.name, cx));
        }
        self.texts = Texts::of(&mirror);
        self.mirror = mirror;
        self.rows = plan(self.section, self.mirror.profile_form, &self.mirror.spotify);
        // The rows are all measured again (there are few): a changed explanation can change the height.
        set_rows(&self.list, self.rows.len());
        cx.notify();
    }

    /// «Salva il profilo» or Enter in a field; with `share` it also changes the sharing of the activity (which uses
    /// the saved profile, not the half-filled fields).
    fn save_profile(&mut self, share: Option<bool>, cx: &mut Context<Self>) {
        let (handle, display_name) = match (share, &self.mirror.profile) {
            (Some(_), Some(saved)) => (saved.handle.clone(), saved.name.clone()),
            (Some(_), None) => return,
            (None, _) => {
                (self.handle.read(cx).text().to_owned(), self.name.read(cx).text().trim().to_owned())
            }
        };
        self.core.read(cx).social(SocialCmd::SaveProfile { handle, display_name, share_activity: share });
    }

    /// Shows the category list (`None`) or a category (`Shell::page_shown`; the enter comes after).
    pub fn show(&mut self, section: Option<Section>, cx: &mut Context<Self>) {
        if section != self.section {
            self.section = section;
            self.rows = plan(section, self.mirror.profile_form, &self.mirror.spotify);
            set_rows(&self.list, self.rows.len());
            to_top(&self.list);
            cx.notify();
        }
    }

    fn notice(&mut self, notice: Notice, cx: &mut Context<Self>) {
        cx.emit(PageEvent::Notice(notice));
    }

    fn playback(&self, command: PlaybackCmd, cx: &App) {
        self.core.read(cx).playback(command);
    }

    /// A core field that the frontend writes (Discord, the server): the current configuration with that
    /// field changed. The core ignores the fields that its domains own.
    fn store(&self, change: impl FnOnce(&mut CoreConfig), cx: &App) {
        let core = self.core.read(cx);
        let mut config = (*core.snapshot().settings.config).clone();
        change(&mut config);
        core.settings(SettingsCmd::Store(Box::new(config)));
    }

    fn set_catalog_source(&mut self, source: psytify_core::config::CatalogSource, cx: &mut Context<Self>) {
        if source == self.mirror.catalog_source {
            return;
        }
        self.notice(Notice::info(format!("Fonte catalogo: {}", source.label())), cx);
        self.store(move |config| config.catalog_source = source, cx);
    }

    fn set_quality(&mut self, quality: Quality, cx: &mut Context<Self>) {
        if quality != self.mirror.quality {
            self.notice(Notice::info(format!("Qualità {}: vale dal prossimo brano", quality.label())), cx);
        }
        self.playback(PlaybackCmd::Quality(quality), cx);
    }

    fn set_sleep(&mut self, choice: Option<SleepChoice>, cx: &mut Context<Self>) {
        self.notice(Notice::info(sleep_notice(choice)), cx);
        self.playback(PlaybackCmd::Sleep(choice), cx);
    }

    /// «Riduci il movimento»: it is saved among this interface's preferences and applies at once. The core listens
    /// to the system only while the choice follows it.
    fn set_motion(&mut self, pref: MotionPref, cx: &mut Context<Self>) {
        if pref == self.mirror.motion {
            return;
        }
        let core = self.core.read(cx);
        core.settings(SettingsCmd::SaveUiPrefs(pref.prefs()));
        core.settings(SettingsCmd::WatchSystemMotion(pref == MotionPref::System));
        apply_reduce_motion(motion_reduced(pref, self.mirror.system_motion), cx);
        let mut mirror = self.mirror.clone();
        mirror.motion = pref;
        self.take(mirror, cx);
    }

    /// «Luce»: saved with the frontend preferences and applied at once (the publication applies it again, which
    /// changes nothing).
    fn set_light(&mut self, light: Light, cx: &mut Context<Self>) {
        if light == self.mirror.light {
            return;
        }
        self.core.read(cx).settings(SettingsCmd::SaveUiPrefs(crate::world::light_prefs(light)));
        crate::world::apply_light(light, cx);
        let mut mirror = self.mirror.clone();
        mirror.light = light;
        self.take(mirror, cx);
    }

    /// «Colore di casa»: saved with the frontend preferences and applied at once.
    fn set_house(&mut self, house: usize, cx: &mut Context<Self>) {
        if house == self.mirror.house {
            return;
        }
        self.core.read(cx).settings(SettingsCmd::SaveUiPrefs(crate::world::house_prefs(house)));
        crate::world::apply_house(house, cx);
        let mut mirror = self.mirror.clone();
        mirror.house = house;
        self.take(mirror, cx);
    }

    /// The UI zoom: saved with the frontend preferences; the window applies it when the core publishes.
    fn set_zoom(&mut self, pref: ZoomPref, cx: &mut Context<Self>) {
        if pref != self.mirror.zoom {
            self.core.read(cx).settings(SettingsCmd::SaveUiPrefs(pref.prefs()));
        }
    }

    /// «Usa» or Enter in the server field: an empty address or one equal to the default
    /// goes back to the default; an invalid one gives a notice and changes nothing.
    fn apply_server(&mut self, text: &str, cx: &mut Context<Self>) {
        let server = config::normalize_server(text);
        match base_host(server.as_deref().unwrap_or(config::default_api_url())) {
            Err(error) => self.notice(Notice::error(error.to_string()), cx),
            Ok(host) => {
                if server == self.mirror.server {
                    return;
                }
                self.notice(Notice::info(format!("Server: {host}")), cx);
                self.store(move |config| config.server = server, cx);
            }
        }
    }

    /// «Usa» or Enter in the Discord ID field: empty goes back to the build's app.
    fn apply_discord_id(&mut self, text: &str, cx: &mut Context<Self>) {
        let id = text.trim().to_owned();
        if id == self.mirror.discord_id {
            return;
        }
        self.store(move |config| config.discord_app_id = id, cx);
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let margin = self.frame.margin();
        let Some(section) = self.section else {
            return div()
                .w_full()
                .pb(dp(SPACE_5))
                .child(PageTitle::screen("Impostazioni").margin(margin))
                .into_any_element();
        };
        use crate::theme::md::{self, MdText};
        let back = crate::md::tap::Tap::new("settings-back", icons::ARROW_BACK_IOS_NEW, md::on_surface())
            .sized(20.0, 40.0)
            .tip("Impostazioni")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Up(Page::Settings(None)))));
        div()
            .w_full()
            .flex()
            .flex_col()
            .pb(dp(SPACE_3))
            .child(
                div()
                    .pl(dp((margin - 12.0).max(0.0)))
                    .pt(dp(SPACE_3))
                    .flex()
                    .items_center()
                    .gap(dp(4.0))
                    .child(back)
                    .child(
                        div()
                            .md(md::type_::BODY_MEDIUM)
                            .text_color(md::on_surface_variant())
                            .child("Impostazioni"),
                    ),
            )
            .child(PageTitle::screen(section.label()).margin(margin))
            .into_any_element()
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame != self.frame.frame {
            self.frame.frame = frame;
            cx.notify();
        }
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if ix == 0 {
            let header = self.header(cx);
            return self.frame.wrap(header, 0, window);
        }
        let section = 1 + self.rows.iter().take(ix).filter(|row| matches!(row, Row::Heading(_))).count();
        let on_table = |row: &Row| matches!(row, Row::Heading(_) | Row::Gap);
        let at = ix - 1;
        let element = match self.rows.get(at).copied() {
            Some(row) if on_table(&row) => self.row(row, window, cx),
            Some(row) => {
                let content = self.row(row, window, cx);
                self.frame.slab_row(&self.rows, at, |row| !on_table(row), content)
            }
            None => div().into_any_element(),
        };
        self.frame.wrap(ending(element, ix == self.rows.len()), section, window)
    }

    fn row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let margin = self.frame.margin();
        let m = &self.mirror;
        match row {
            Row::Category(section) => {
                let ix = section.ix();
                SettingCategory::new(
                    ("settings-category", ix),
                    section.icon(),
                    section.label(),
                    self.texts.summaries.get(ix).cloned().unwrap_or_default(),
                )
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(PageEvent::Open(Page::Settings(Some(section))))
                }))
                .into_any_element()
            }
            Row::Light => {
                let current = LIGHTS.iter().position(|light| *light == m.light);
                SettingRow::new("Luce")
                    .description(crate::world::light_detail(m.light))
                    .control(
                        Select::new("set-light", self.light_options.clone(), current)
                            .min_width(MENU_W / 2.0)
                            .on_select(self.select(|this, ix, cx| {
                                if let Some(light) = LIGHTS.get(ix) {
                                    this.set_light(*light, cx);
                                }
                            }, cx)),
                    )
                    .into_any_element()
            }
            Row::House => {
                let items = WORLDS
                    .iter()
                    .map(|world| Swatch { label: world.label.into(), fill: world.ground, ink: world.ink })
                    .collect();
                SettingRow::new("Colore di casa")
                    .description(format!(
                        "{}. Ogni disco apre comunque il mondo della sua copertina.",
                        crate::world::of(m.house).label
                    ))
                    .control(Swatches::new("set-house", items, Some(m.house)).on_select(self.select(
                        |this, ix, cx| this.set_house(ix, cx),
                        cx,
                    )))
                    .into_any_element()
            }
            Row::Heading(title) => {
                crate::components::setting_row::setting_title(title.into(), margin).into_any_element()
            }
            Row::Gap => setting_gap().into_any_element(),
            Row::Quality => {
                let current = usize::from(m.quality == Quality::Standard);
                SettingRow::new("Qualità d'ascolto")
                    .description(quality_detail(m.quality))
                    .control(
                        Select::new("set-quality", self.quality_options.clone(), Some(current))
                            .min_width(MENU_W / 2.0)
                            .on_select(self.select(|this, ix, cx| {
                                let quality = if ix == 0 { Quality::Lossless } else { Quality::Standard };
                                this.set_quality(quality, cx);
                            }, cx)),
                    )
                    .into_any_element()
            }
            Row::Autoplay => SettingRow::new("Riproduzione automatica")
                .description(if m.autoplay {
                    "Quando la coda sta per finire, aggiunge brani dello stesso artista e simili: la musica continua da sola."
                } else {
                    "Finita la coda, la musica si ferma."
                })
                .control(Toggle::new("set-autoplay", m.autoplay).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let on = !this.mirror.autoplay;
                        this.playback(PlaybackCmd::Autoplay(on), cx);
                    },
                )))
                .into_any_element(),
            Row::VideoInsteadOfLyrics => SettingRow::new("Videoclip al posto della copertina")
                .description(if m.video_instead_of_lyrics {
                    "Se il brano ha un videoclip ufficiale (o un video dal vivo), lo mostra dove c'è la copertina; \
                     il testo e i comandi restano dove sono. Spento, non carica né riproduce alcun video."
                } else {
                    "Nessun video viene cercato, caricato o riprodotto: c'è sempre la copertina. \
                     Risparmia dati, memoria e batteria."
                })
                .control(Toggle::new("set-video-lyrics", m.video_instead_of_lyrics).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let on = !this.mirror.video_instead_of_lyrics;
                        this.store(move |config| config.video_instead_of_lyrics = on, cx);
                    },
                )))
                .into_any_element(),
            Row::StageFace => {
                let faces = stage_faces(m.video_instead_of_lyrics);
                let current = faces.iter().position(|face| *face == m.face.shown(m.video_instead_of_lyrics));
                let labels: Vec<SharedString> = faces.iter().map(|face| face.label().into()).collect();
                SettingRow::new("A schermo intero")
                    .description("Il giradischi, il videoclip su tutto lo schermo o la scena 3D. Si cambia anche da lì, in alto.")
                    .control(
                        Select::new("set-stage", labels, current)
                            .min_width(MENU_W / 2.0)
                            .on_select(self.select(|this, ix, cx| {
                                if let Some(face) = stage_faces(this.mirror.video_instead_of_lyrics).get(ix) {
                                    this.core.read(cx).settings(SettingsCmd::SaveUiPrefs(face.prefs()));
                                }
                            }, cx)),
                    )
                    .into_any_element()
            }
            Row::Sleep => SettingRow::new("Timer di spegnimento")
                .description("Ferma la musica dopo un tempo o alla fine del brano.")
                .control(
                    Select::new("set-sleep", self.sleep_options.clone(), Some(sleep_index(m.sleep)))
                        .min_width(MENU_W / 2.0)
                        .on_select(self.select(|this, ix, cx| {
                            let choice = ix.checked_sub(1).and_then(|ix| SleepChoice::ALL.get(ix).copied());
                            this.set_sleep(choice, cx);
                        }, cx)),
                )
                .into_any_element(),
            Row::CloseToTray => SettingRow::new("Chiudi nella barra di sistema")
                .description(
                    "Chiudendo la finestra la musica continua e Psytify resta nell'area di notifica. Senza area di \
                     notifica, o da «Esci», si chiude davvero.",
                )
                .control(Toggle::new("set-close-to-tray", m.close_to_tray).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let on = !this.mirror.close_to_tray;
                        this.core.read(cx).settings(SettingsCmd::SaveUiPrefs(crate::life::close_to_tray_prefs(on)));
                    },
                )))
                .into_any_element(),
            Row::ClickSound => SettingRow::new("Suono dei pulsanti")
                .description("Un tocco discreto quando premi pulsanti e selezioni.")
                .control(Toggle::new("set-click-sound", m.click_sound).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let on = !this.mirror.click_sound;
                        this.core.read(cx).settings(SettingsCmd::SaveUiPrefs(crate::life::click_sound_prefs(on)));
                    },
                )))
                .into_any_element(),
            Row::Zoom => {
                let current = ZoomPref::options().iter().position(|pref| *pref == m.zoom);
                SettingRow::new("Dimensione dell'interfaccia")
                    .description(
                        "Automatica segue la larghezza della finestra. Ctrl = e Ctrl - cambiano, Ctrl 0 torna ad automatica.",
                    )
                    .control(
                        Select::new("set-zoom", self.zoom_options.clone(), current)
                            .min_width(MENU_W / 2.0)
                            .on_select(self.select(|this, ix, cx| {
                                if let Some(pref) = ZoomPref::options().get(ix) {
                                    this.set_zoom(*pref, cx);
                                }
                            }, cx)),
                    )
                    .into_any_element()
            }
            Row::ReduceMotion => {
                let current = MotionPref::ALL.iter().position(|pref| *pref == m.motion);
                SettingRow::new("Riduci il movimento")
                    .description(self.texts.motion_detail.clone())
                    .control(
                        Select::new("set-motion", self.motion_options.clone(), current)
                            .min_width(MENU_W / 2.0)
                            .on_select(self.select(|this, ix, cx| {
                                if let Some(pref) = MotionPref::ALL.get(ix) {
                                    this.set_motion(*pref, cx);
                                }
                            }, cx)),
                    )
                    .into_any_element()
            }
            Row::EqEnabled => SettingRow::new("Equalizzatore a 10 bande")
                .description("Dai più corpo ai bassi o alla voce. Si sente subito.")
                .control(Toggle::new("set-eq", m.eq.enabled).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let on = !this.mirror.eq.enabled;
                        this.playback(PlaybackCmd::EqualizerEnabled(on), cx);
                    },
                )))
                .into_any_element(),
            Row::EqAuto => SettingRow::new("Automatico")
                .description(
                    "Analizza i primi secondi di ogni brano e regola le bande in modo dolce (±6 dB). \
                     Le regolazioni manuali restano salve.",
                )
                .control(
                    Toggle::new("set-eq-auto", m.eq.auto_eq)
                        .disabled(!m.eq.enabled)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            let on = !this.mirror.eq.auto_eq;
                            this.playback(PlaybackCmd::EqualizerAuto(on), cx);
                        })),
                )
                .into_any_element(),
            Row::EqPreset => {
                let auto_active = m.eq.enabled && m.eq.auto_eq;
                SettingRow::new("Preset")
                    .description(if auto_active {
                        "In pausa mentre Automatico è attivo: il tuo preset manuale resta salvo."
                    } else {
                        "Regolazioni pronte. Muovere una banda le personalizza."
                    })
                    .control(
                        Select::new(
                            "set-preset",
                            self.preset_options.clone(),
                            if auto_active { None } else { preset_index(&m.eq.gains) },
                        )
                        .placeholder(if auto_active { "Automatico" } else { "Personalizzato" })
                        .disabled(auto_active)
                        .min_width(MENU_W / 2.0)
                        .on_select(self.select(|this, ix, cx| {
                            if let Some((_, gains)) = PRESETS.get(ix) {
                                this.playback(PlaybackCmd::EqualizerGains(*gains), cx);
                            }
                        }, cx)),
                    )
                    .into_any_element()
            }
            Row::EqBands => self.bands(window, cx),
            Row::DownloadQuality => {
                let current = DownloadQuality::ALL.iter().position(|quality| *quality == m.download_quality);
                SettingRow::new("Qualità dei download")
                    .description(self.texts.download_detail.clone())
                    .control(
                        Select::new("set-download", self.download_options.clone(), current)
                            .min_width(MENU_W * 0.75)
                            .on_select(self.select(|this, ix, cx| {
                                if let Some(quality) = DownloadQuality::ALL.get(ix) {
                                    this.core.read(cx).downloads(DownloadsCmd::SetQuality(*quality));
                                }
                            }, cx)),
                    )
                    .into_any_element()
            }
            Row::Folder => SettingRow::new("Cartella dei download")
                .description(self.texts.folder.clone())
                .control(Button::new("set-folder", "Apri cartella").secondary().on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.core.read(cx).downloads(DownloadsCmd::OpenFolder),
                )))
                .into_any_element(),
            Row::Space => SettingRow::new("Sul dispositivo")
                .description(self.texts.space.clone())
                .control(Button::new("set-space", "Vai a Scaricati").secondary().on_click(cx.listener(
                    |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Downloads)),
                )))
                .into_any_element(),
            Row::Account => self.account(cx),
            Row::CatalogSource => {
                use psytify_core::config::CatalogSource;
                let current = usize::from(m.catalog_source == CatalogSource::Server);
                SettingRow::new("Fonte per i brani")
                    .description(match m.catalog_source {
                        CatalogSource::Spotify => {
                            "Spotify (predefinito): cerca brani, album e playlist su Spotify anche senza accesso; \
                             l'audio arriva sempre dal tuo server."
                        }
                        CatalogSource::Server => {
                            "Catalogo server: usa la ricerca e i metadati integrati del tuo server Psytify."
                        }
                    })
                    .control(
                        Select::new("set-catalog-source", self.catalog_source_options.clone(), Some(current))
                            .min_width(MENU_W / 2.0)
                            .on_select(self.select(
                                |this, ix, cx| {
                                    let source =
                                        if ix == 0 { CatalogSource::Spotify } else { CatalogSource::Server };
                                    this.set_catalog_source(source, cx);
                                },
                                cx,
                            )),
                    )
                    .into_any_element()
            }
            Row::Spotify
            | Row::SpotifyLogin
            | Row::SpotifyCookie
            | Row::SpotifyWait
            | Row::SpotifyAccount
            | Row::SpotifyLibrary => self.spotify(row, cx),
            Row::ImportLink => SettingRow::new("Porta qui una playlist")
                .description("Basta il link: Spotify, YouTube, Deezer o SoundCloud.")
                .control(Button::new("set-import", "Incolla un link").secondary().on_click(cx.listener(
                    |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Dialog(DialogRequest::ImportLink)),
                )))
                .into_any_element(),
            Row::OwnProfile => {
                let handle = self.mirror.profile.as_ref().map(|p| p.handle.clone()).unwrap_or_default();
                SettingRow::new("Il tuo profilo")
                    .description("Come ti vedono gli amici: ascolti, artisti e playlist pubbliche.")
                    .control(Button::new("set-own-profile", "Apri").secondary().on_click(cx.listener(
                        move |_, _: &ClickEvent, _, cx| cx.emit(PageEvent::OpenProfile(handle.clone())),
                    )))
                    .into_any_element()
            }
            Row::Handle => SettingRow::new("Nome utente")
                .description("Gli amici ti trovano così: da 3 a 30 fra lettere, cifre e _.")
                .control(div().w(dp(MENU_W)).h(dp(CONTROL_H_LARGE)).child(self.handle.clone()))
                .into_any_element(),
            Row::Name => SettingRow::new("Nome")
                .description("Il nome che vedono gli altri.")
                .control(div().w(dp(MENU_W)).h(dp(CONTROL_H_LARGE)).child(self.name.clone()))
                .into_any_element(),
            Row::SaveProfile => {
                let saving = m.profile_saving;
                SettingRow::new("")
                    .control(
                        Button::new("set-save-profile", if saving { "Salvataggio…" } else { "Salva il profilo" })
                            .primary()
                            .loading(saving)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_profile(None, cx))),
                    )
                    .into_any_element()
            }
            Row::ShareActivity => {
                let on = m.profile.as_ref().is_some_and(|p| p.share);
                SettingRow::new("Condividi cosa ascolti")
                    .description(if on {
                        "Gli amici vedono il brano che stai ascoltando e i tuoi ascolti recenti."
                    } else {
                        "Nessuno vede cosa ascolti: gli amici vedono solo il tuo nome."
                    })
                    .control(Toggle::new("set-share", on).disabled(m.profile_saving).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.save_profile(Some(!on), cx),
                    )))
                    .into_any_element()
            }
            Row::Discord => SettingRow::new("Mostra su Discord cosa ascolti")
                .description(self.texts.discord_detail.clone())
                .control(Toggle::new("set-discord", m.discord).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        let on = !this.mirror.discord;
                        this.store(move |config| config.discord_presence = on, cx);
                    },
                )))
                .into_any_element(),
            Row::DiscordId => self.discord_id_row(cx),
            Row::About => self.about(),
            Row::Server => self.server_row(cx),
            Row::Update => self.update(cx),
            Row::Shortcut(ix) => match SHORTCUTS.get(ix) {
                Some((what, keys)) => shortcut_row(*what, keys).into_any_element(),
                None => div().into_any_element(),
            },
            Row::Credit(ix) => match CREDITS.get(ix) {
                Some((title, text)) => SettingRow::new(*title).description(*text).into_any_element(),
                None => div().into_any_element(),
            },
        }
    }

    /// Adapts a choice of a `Select` (the index) to a method of the page.
    fn select(
        &self,
        f: impl Fn(&mut Self, usize, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(usize, &mut Window, &mut App) + 'static {
        let pick = cx.listener(move |this, ix: &usize, _, cx| f(this, *ix, cx));
        move |ix, window, cx| pick(&ix, window, cx)
    }

    /// The ten bands: every movement is heard at once (`EqualizerBand`), the release saves (`Save`).
    /// When Automatico is active, shows the live applied curve labelled «Automatico» read-only.
    fn bands(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let auto_active = self.mirror.eq.enabled && self.mirror.eq.auto_eq;
        let change = cx.listener(|this, (band, fraction): &(usize, f32), _, cx| {
            this.playback(PlaybackCmd::EqualizerBand { band: *band, gain: band_gain(*fraction) }, cx);
        });
        let commit = cx.listener(|this, _: &(), _, cx| this.playback(PlaybackCmd::Save, cx));
        let mut bank = SliderBank::new("set-bands", self.texts.band_values.clone())
            .values_text(self.texts.band_texts.clone())
            .names(BAND_LABELS.iter().map(|label| SharedString::from(*label)).collect())
            .tick(0.5)
            .step(0.5 / (2.0 * eq::MAX_GAIN_DB))
            .disabled(auto_active);
        if !auto_active {
            bank = bank
                .on_change(move |band, fraction, window, cx| change(&(band, fraction), window, cx))
                .on_commit(move |_, _, window, cx| commit(&(), window, cx));
        }
        let mut column =
            div().w_full().flex().flex_col().items_start().gap(dp(SPACE_4)).px(dp(SPACE_6)).py(dp(SPACE_5));
        if auto_active {
            column = column.child(Badge::new("Automatico", BadgeKind::New));
        }
        column
            .child(bank)
            .child(
                div()
                    .type_role(TYPE_META)
                    .text_color(col(TEXT_TERTIARY))
                    .child(if auto_active {
                        "Curva automatica applicata al brano (±6 dB). Disattiva Automatico per tornare alle bande manuali."
                    } else {
                        "Guadagno in dB per banda, da −12 a +12. Vale anche mentre un brano suona."
                    }),
            )
            .into_any_element()
    }

    fn account(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.mirror.account {
            AccountShown::Unavailable => SettingRow::new("Accesso non configurato")
                .description("Imposta clerk_issuer in config.json per attivarlo.")
                .into_any_element(),
            AccountShown::SignedOut => SettingRow::new("Accedi a Psytify")
                .description(
                    "Facoltativo: catalogo e ascolto restano liberi. Con l'account trovi gli amici e vedi cosa ascoltano.",
                )
                .control(Button::new("set-signin", "Accedi").secondary().on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::SignIn))),
                ))
                .into_any_element(),
            AccountShown::Working => SettingRow::new("Accesso in corso")
                .description("Un momento…")
                .control(crate::md::progress::Spinner::new())
                .into_any_element(),
            AccountShown::SignedIn(who) => SettingRow::new("Collegato")
                .description(who.clone())
                .control(Button::new("set-signout", "Esci").secondary().on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.core.read(cx).social(SocialCmd::SignOut),
                )))
                .into_any_element(),
        }
    }

    /// Takes the pasted `sp_dc` cookie from the masked field and asks the core to connect.
    fn connect_spotify(&mut self, cx: &mut Context<Self>) {
        let cookie = self.spotify_cookie.update(cx, SearchField::take);
        self.core.read(cx).spotify(SpotifyCmd::Connect { cookie: psytify_core::auth::Secret::new(cookie) });
    }

    /// The rows of *Fonti* › Spotify.
    fn spotify(&self, row: Row, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::SpotifyLogin => SettingRow::new("Accedi con Spotify")
                .description(
                    "Apre la finestra di accesso a Spotify e collega il tuo account automaticamente appena entri.",
                )
                .control(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(SPACE_3))
                        .child(Button::new("set-spotify-login", "Accedi con Spotify").primary().on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.core.read(cx).spotify(SpotifyCmd::Login);
                            }),
                        ))
                        .child(Button::new("set-spotify-web", "Apri nel browser").secondary().on_click(
                            |_, _, _| {
                                psytify_core::platform::open_url(SPOTIFY_WEB);
                            },
                        )),
                )
                .into_any_element(),
            Row::SpotifyCookie => SettingRow::new("Oppure incolla il cookie sp_dc")
                .description("Alternativa manuale: resta solo su questo computer, il server non lo vede mai.")
                .control(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(SPACE_3))
                        .child(div().w(dp(MENU_W)).child(self.spotify_cookie.clone()))
                        .child(Button::new("set-spotify-connect", "Collega").secondary().on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.connect_spotify(cx);
                            }),
                        )),
                )
                .into_any_element(),
            Row::SpotifyWait => SettingRow::new("Accesso a Spotify in corso…")
                .description("Completa l'accesso nella finestra di Spotify: Psytify si collegherà da solo.")
                .control(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(SPACE_4))
                        .child(crate::md::progress::Spinner::new())
                        .child(Button::new("set-spotify-cancel", "Annulla").secondary().on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.core.read(cx).spotify(SpotifyCmd::Cancel);
                            }),
                        )),
                )
                .into_any_element(),
            Row::SpotifyAccount => {
                let SpotifyShown::On { name, .. } = &self.mirror.spotify else {
                    return div().into_any_element();
                };
                SettingRow::new(format!("Collegato come {name}"))
                    .description("Psytify legge soltanto: non cambia nulla nel tuo Spotify.")
                    .control(Button::new("set-spotify-off", "Scollega").secondary().on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| this.core.read(cx).spotify(SpotifyCmd::Disconnect),
                    )))
                    .into_any_element()
            }
            Row::SpotifyLibrary => {
                let SpotifyShown::On { library, .. } = &self.mirror.spotify else {
                    return div().into_any_element();
                };
                let (line, failed) = match library {
                    LibraryShown::Reading => ("Leggo la tua libreria…".to_owned(), false),
                    LibraryShown::Failed(why) => (why.clone(), true),
                    LibraryShown::Found(found) => (found.clone(), false),
                };
                let reading = *library == LibraryShown::Reading;
                let refresh = Button::new("set-spotify-refresh", "Aggiorna")
                    .secondary()
                    .loading(reading)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.core.read(cx).spotify(SpotifyCmd::Refresh);
                    }));
                let open = Button::new("set-spotify-open", "Apri").primary().on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PageEvent::Open(Page::Library))),
                );
                SettingRow::new("La trovi in Libreria")
                    .description(line)
                    .error(failed)
                    .control(div().flex().items_center().gap(dp(SPACE_3)).child(refresh).child(open))
                    .into_any_element()
            }
            _ => SettingRow::new("La tua libreria di Spotify, qui")
                .description(
                    "Playlist, album salvati, Mi piace e i più ascoltati. Da Spotify arrivano solo i titoli: \
                     la musica la trova il tuo server.",
                )
                .into_any_element(),
        }
    }

    /// The mark, the name and the version.
    fn about(&self) -> AnyElement {
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(dp(SPACE_5))
            .px(dp(SPACE_5))
            .py(dp(SPACE_5))
            .child(crate::md::brand::mark(72.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(dp(2.0))
                    .child(div().display(PAGE).text_color(md::on_surface()).child("Psytify"))
                    .child(div().type_role(TYPE_BODY).text_color(md::soft()).child(format!(
                        "Versione {}. Il lettore da scrivania del catalogo Psytify.",
                        self.version
                    ))),
            )
            .into_any_element()
    }

    fn server_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut actions = div()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .child(div().w(dp(MENU_W)).child(self.server.clone()))
            .child(Button::new("set-server-use", "Usa").secondary().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    let text = this.server.read(cx).text().to_owned();
                    this.apply_server(&text, cx);
                },
            )));
        if self.mirror.server.is_some() {
            actions = actions.child(
                Button::new("set-server-reset", "Predefinito")
                    .secondary()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.apply_server("", cx))),
            );
        }
        SettingRow::new("Server")
            .description(self.texts.server_detail.clone())
            .control(actions)
            .into_any_element()
    }

    fn discord_id_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut actions = div()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .child(div().w(dp(MENU_W)).child(self.discord_id.clone()))
            .child(Button::new("set-discord-id-use", "Usa").secondary().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    let text = this.discord_id.read(cx).text().to_owned();
                    this.apply_discord_id(&text, cx);
                },
            )));
        if !self.mirror.discord_id.is_empty() {
            actions = actions.child(
                Button::new("set-discord-id-reset", "Predefinito")
                    .secondary()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.apply_discord_id("", cx))),
            );
        }
        SettingRow::new("ID applicazione Discord")
            .description(
                "Di solito non serve: Psytify usa la sua app Discord. Il pulsante «Scarica Psytify» lo vedono gli altri sul tuo profilo, non tu.",
            )
            .control(actions)
            .into_any_element()
    }

    fn update(&self, cx: &mut Context<Self>) -> AnyElement {
        let control = update_line(&self.mirror.update, Place::Settings).and_then(|line| line.control);
        let control: AnyElement = match control.unwrap_or(UpdateControl::Check { checking: false }) {
            UpdateControl::Download => Button::new("set-update", "Aggiorna ora")
                .primary()
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).downloads(DownloadsCmd::DownloadUpdate)
                }))
                .into_any_element(),
            // The ten-step bar of the banner; without the length (the loader in the banner) the text is enough.
            UpdateControl::Steps(Some(percent)) => {
                DownloadSteps::new(f32::from(percent) / 100.0).into_any_element()
            }
            UpdateControl::Steps(None) => {
                div().type_role(TYPE_META).text_color(col(TEXT_TERTIARY)).child("In corso").into_any_element()
            }
            UpdateControl::Installing => LoadingIndicator::new().into_any_element(),
            UpdateControl::Reveal => Button::new("set-update", "Apri cartella")
                .secondary()
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).downloads(DownloadsCmd::RevealUpdate)
                }))
                .into_any_element(),
            UpdateControl::Check { checking } => Button::new("set-update", "Controlla ora")
                .secondary()
                .loading(checking)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).downloads(DownloadsCmd::CheckUpdate(UpdateCheck::Manual))
                }))
                .into_any_element(),
        };
        SettingRow::new("Aggiornamento")
            .description(self.texts.update_detail.clone())
            .control(control)
            .into_any_element()
    }
}

/// «Riduci il movimento» for the whole app, before the first draw: it reads the preference, turns on listening
/// to the system if the preference follows it, and applies the choice; then it redoes it at every publication of
/// the settings (the saved preference, or the system changing: power saving, animations). The
/// redraw happens only when the motion in force really changes.
pub fn follow_motion(core: &Entity<CoreModel>, cx: &mut App) {
    let model = core.read(cx);
    let settings = Arc::clone(&model.snapshot().settings);
    let pref = MotionPref::read(&settings.ui);
    model.settings(SettingsCmd::WatchSystemMotion(pref == MotionPref::System));
    apply_reduce_motion(motion_reduced(pref, settings.system_motion), cx);
    cx.subscribe(core, |core, changed: &Changed, cx| {
        if changed.settings {
            let settings = Arc::clone(&core.read(cx).snapshot().settings);
            apply_reduce_motion(motion_reduced(MotionPref::read(&settings.ui), settings.system_motion), cx);
        }
    })
    .detach();
}

/// Applies the preference to the sprite store and redraws the windows, so every animation follows the
/// choice at once (including the cached views).
/// GPUI's signal too (`App::set_reduce_motion`, read by its animated elements) follows the choice.
pub fn apply_reduce_motion(on: bool, cx: &mut App) {
    if cx.try_global::<MotionClock>().is_none() {
        return;
    }
    let changed = cx.update_global::<MotionClock, _>(|store, _| store.set_reduce_motion_pref(on));
    let effective = cx.global::<MotionClock>().reduce_motion();
    cx.set_reduce_motion(effective);
    if changed {
        cx.refresh_windows();
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame.begin(window, Some(&self.list));
        div()
            .relative()
            .size_full()
            .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_every_category_and_each_category_its_groups() {
        let list = plan(None, ProfileForm::Saved, &SpotifyShown::Off);
        assert_eq!(list, Section::ALL.iter().copied().map(Row::Category).collect::<Vec<_>>());
        assert_eq!(
            plan(Some(Section::Appearance), ProfileForm::None, &SpotifyShown::Off),
            vec![
                Row::Heading("Interfaccia"),
                Row::Light,
                Row::House,
                Row::Gap,
                Row::Heading("Movimento"),
                Row::ReduceMotion,
                Row::Gap,
                Row::Heading("Dimensioni"),
                Row::Zoom,
            ]
        );
        assert_eq!(plan(Some(Section::Playback), ProfileForm::None, &SpotifyShown::Off)[1], Row::Quality);
        assert_eq!(
            plan(Some(Section::Sound), ProfileForm::None, &SpotifyShown::Off).last(),
            Some(&Row::EqBands)
        );
        assert_eq!(
            plan(Some(Section::Downloads), ProfileForm::None, &SpotifyShown::Off)[1],
            Row::DownloadQuality
        );
        let system = plan(Some(Section::System), ProfileForm::None, &SpotifyShown::Off);
        assert_eq!(&system[..3], &[Row::Heading("Finestra"), Row::CloseToTray, Row::ClickSound]);
        assert!(system.contains(&Row::Server) && system.contains(&Row::Update));
        assert_eq!(system.iter().filter(|row| matches!(row, Row::Shortcut(_))).count(), SHORTCUTS.len());
        let about = plan(Some(Section::About), ProfileForm::None, &SpotifyShown::Off);
        assert_eq!(about[0], Row::About);
        assert_eq!(about.last(), Some(&Row::Credit(CREDITS.len() - 1)));
        assert_eq!(
            CREDITS,
            [("Autore", "PsyMariux"), ("Licenza", "GNU Affero General Public License v3.0 (AGPL-3.0-only)"),]
        );
        assert!(quality_detail(Quality::Lossless).contains("Internet Archive"));
        assert!(quality_detail(Quality::Lossless).contains("altre fonti lossless"));
    }

    #[test]
    fn every_setting_is_reachable_from_one_category() {
        let all: Vec<Row> = Section::ALL
            .iter()
            .flat_map(|section| plan(Some(*section), ProfileForm::Saved, &SpotifyShown::Off))
            .filter(|row| !matches!(row, Row::Heading(_) | Row::Gap | Row::Shortcut(_) | Row::Credit(_)))
            .collect();
        for row in [
            Row::Quality,
            Row::Autoplay,
            Row::VideoInsteadOfLyrics,
            Row::StageFace,
            Row::Sleep,
            Row::CloseToTray,
            Row::ClickSound,
            Row::Zoom,
            Row::Light,
            Row::House,
            Row::ReduceMotion,
            Row::EqEnabled,
            Row::EqAuto,
            Row::EqPreset,
            Row::EqBands,
            Row::CatalogSource,
            Row::SpotifyLogin,
            Row::SpotifyCookie,
            Row::ImportLink,
            Row::DownloadQuality,
            Row::Folder,
            Row::Space,
            Row::Account,
            Row::OwnProfile,
            Row::Handle,
            Row::Name,
            Row::SaveProfile,
            Row::ShareActivity,
            Row::Discord,
            Row::About,
            Row::Server,
            Row::Update,
        ] {
            assert_eq!(all.iter().filter(|r| **r == row).count(), 1, "{row:?} once");
        }
        for section in Section::ALL {
            let key = match section {
                Section::Appearance => "appearance",
                Section::Playback => "playback",
                Section::Sound => "sound",
                Section::Sources => "sources",
                Section::Downloads => "downloads",
                Section::Account => "account",
                Section::System => "system",
                Section::About => "about",
            };
            assert_eq!(Section::from_arg(key), Some(section));
        }
    }

    #[test]
    fn the_discord_rows_are_always_there_and_the_line_follows_the_link() {
        let system = plan(Some(Section::System), ProfileForm::None, &SpotifyShown::Off);
        assert!(system.contains(&Row::Discord) && system.contains(&Row::DiscordId));
        let line = |on, id: &str, status| discord_line(on, id, &status);
        assert!(line(false, "1", DiscordStatus::NotRunning).starts_with("Spento"));
        assert_eq!(
            line(true, "12x", DiscordStatus::Searching),
            "ID applicazione non valido: sono solo cifre"
        );
        assert_eq!(line(true, "123", DiscordStatus::NotRunning), "Discord non è aperto su questo computer");
        assert_eq!(
            line(true, "123", DiscordStatus::Connected(Some("marea".into()))),
            "Connesso a Discord come marea"
        );
        assert_eq!(
            line(true, "123", DiscordStatus::Rejected),
            "Discord non riconosce questo ID applicazione"
        );
        assert_eq!(discord_app_id("5"), "5");
        assert_eq!(discord_app_id(""), DEFAULT_DISCORD_APP_ID);
    }

    #[test]
    fn spotify_shows_its_steps_then_the_wait_then_who_is_connected() {
        let rows = |spotify: &SpotifyShown| plan(Some(Section::Sources), ProfileForm::None, spotify);
        let off = rows(&SpotifyShown::Off);
        assert_eq!(off[1], Row::CatalogSource);
        assert_eq!(off[4..7], [Row::Spotify, Row::SpotifyLogin, Row::SpotifyCookie]);
        assert_eq!(rows(&SpotifyShown::Waiting)[4..6], [Row::SpotifyWait, Row::Gap]);
        let mut view = SpotifyView { status: SpotifyStatus::On, ..SpotifyView::default() };
        let on = SpotifyShown::of(&view);
        assert_eq!(rows(&on)[4..6], [Row::SpotifyAccount, Row::SpotifyLibrary]);
        assert!(matches!(&on, SpotifyShown::On { library: LibraryShown::Reading, .. }));

        let set = |open| psytify_core::snapshot::SpotifySet {
            sheet: psytify_core::spotify::top_sheet(),
            count: None,
            open,
        };
        let library = SpotifyLibrary { liked: 1, playlists: vec![set(true), set(false)], albums: vec![] };
        assert_eq!(found(&library), "1 playlist · 0 album · 1 brano che ti piace", "only those that open");
        view.library = Load::Ready(Arc::new(library));
        assert!(matches!(SpotifyShown::of(&view), SpotifyShown::On { library: LibraryShown::Found(_), .. }));
    }

    #[test]
    fn band_positions_map_to_half_decibel_steps_and_back() {
        assert_eq!(band_gain(1.0), eq::MAX_GAIN_DB);
        assert_eq!(band_gain(0.0), -eq::MAX_GAIN_DB);
        assert_eq!(band_gain(0.5), 0.0);
        assert_eq!(band_gain(0.75), 6.0);
        assert_eq!(band_gain(0.52), 0.5);
        for gain in [-12.0, -6.5, 0.0, 3.0, 12.0] {
            assert_eq!(band_gain(band_fraction(gain)), gain);
        }
        assert_eq!(gain_label(0.2), "0");
        assert_eq!(gain_label(3.0), "+3");
        assert_eq!(gain_label(-6.0), "−6");
    }

    #[test]
    fn the_preset_is_found_only_when_every_band_matches() {
        assert_eq!(preset_index(&[0.0; eq::BANDS]), Some(0));
        let mut bass = PRESETS[1].1;
        assert_eq!(preset_index(&bass), Some(1));
        bass[9] = 1.0;
        assert_eq!(preset_index(&bass), None);
    }

    #[test]
    fn the_sleep_choices_start_with_off_and_say_what_they_do() {
        let options = sleep_options();
        assert_eq!(options.len(), SleepChoice::ALL.len() + 1);
        assert_eq!(options[0].as_ref(), "Spento");
        assert_eq!(sleep_index(None), 0);
        assert_eq!(sleep_index(Some(SleepChoice::EndOfTrack)), SleepChoice::ALL.len());
        assert_eq!(sleep_notice(Some(SleepChoice::Minutes(15))), "Timer di spegnimento: 15 minuti");
        assert_eq!(sleep_notice(None), "Timer di spegnimento disattivato");
    }

    #[test]
    fn the_profile_form_comes_with_the_sign_in() {
        let account = plan(Some(Section::Account), ProfileForm::Saved, &SpotifyShown::Off);
        assert_eq!(
            account,
            vec![
                Row::Heading("Account"),
                Row::Account,
                Row::OwnProfile,
                Row::Gap,
                Row::Heading("Profilo"),
                Row::Handle,
                Row::Name,
                Row::SaveProfile,
                Row::ShareActivity,
            ]
        );
        // Without a username: only the fields to choose one.
        let new = plan(Some(Section::Account), ProfileForm::New, &SpotifyShown::Off);
        assert!(
            new.contains(&Row::Handle)
                && !new.contains(&Row::OwnProfile)
                && !new.contains(&Row::ShareActivity)
        );
    }

    #[test]
    fn the_account_line_says_who_is_signed_in() {
        assert_eq!(AccountShown::of(&Account::SignedOut), AccountShown::SignedOut);
        let me = psytify_core::api::Me {
            user_id: "u".into(),
            admin: true,
            profile: Some(psytify_core::api::social::MyProfile {
                handle: "marea".into(),
                display_name: "Marea".into(),
                avatar_url: None,
                share_activity: false,
            }),
        };
        assert_eq!(
            AccountShown::of(&Account::SignedIn(me)),
            AccountShown::SignedIn("Marea · @marea · amministratore".into())
        );
    }

    #[test]
    fn the_motion_preference_reads_the_new_key_and_migrates_the_old_one() {
        let mut ui = Map::new();
        assert_eq!(MotionPref::read(&ui), MotionPref::Full, "il predefinito è «Completo»");
        assert_eq!(MotionPref::default(), MotionPref::Full);
        ui.insert(LEGACY_REDUCE_MOTION_KEY.into(), Value::Bool(false));
        assert_eq!(MotionPref::read(&ui), MotionPref::Full);
        ui.insert(LEGACY_REDUCE_MOTION_KEY.into(), Value::Bool(true));
        assert_eq!(MotionPref::read(&ui), MotionPref::Reduce, "l'interruttore acceso del passo 6.5");
        ui.insert(LEGACY_REDUCE_MOTION_KEY.into(), Value::String("sì".into()));
        assert_eq!(MotionPref::read(&ui), MotionPref::Full, "un valore che non è un booleano");
        ui.insert(LEGACY_REDUCE_MOTION_KEY.into(), Value::Bool(true));
        for pref in MotionPref::ALL {
            let saved = pref.prefs();
            assert_eq!(
                saved.get(LEGACY_REDUCE_MOTION_KEY),
                Some(&Value::Null),
                "la vecchia chiave si toglie"
            );
            let mut next = ui.clone();
            next.extend(saved.into_iter().filter(|(_, value)| !value.is_null()));
            assert_eq!(MotionPref::read(&next), pref, "la chiave nuova vince sulla vecchia");
        }
        ui.insert(MOTION_KEY.into(), Value::String("lento".into()));
        assert_eq!(
            MotionPref::read(&ui),
            MotionPref::Reduce,
            "un valore sconosciuto: vale la vecchia chiave"
        );
    }

    #[test]
    fn a_saved_choice_is_never_overridden_by_the_new_default() {
        for pref in MotionPref::ALL {
            let mut ui = Map::new();
            ui.extend(pref.prefs().into_iter().filter(|(_, value)| !value.is_null()));
            assert_eq!(MotionPref::read(&ui), pref, "{pref:?} stays what was chosen");
        }
        // A config of an older version that followed the system without saving the key now reads as complete: the
        // key was never written, so there is no choice to keep. Following the system is still one click away.
        assert!(!motion_reduced(
            MotionPref::default(),
            SystemMotion { reduced_motion: Some(true), power_saver: Some(true) }
        ));
    }

    #[test]
    fn following_the_system_reduces_only_when_the_system_asks() {
        let full = SystemMotion { reduced_motion: Some(false), power_saver: Some(false) };
        let saver = SystemMotion { power_saver: Some(true), ..full };
        let reduced = SystemMotion { reduced_motion: Some(true), ..full };
        assert!(!motion_reduced(MotionPref::System, full));
        assert!(!motion_reduced(MotionPref::System, SystemMotion::default()), "nessuna risposta: pieno");
        assert!(motion_reduced(MotionPref::System, saver));
        assert!(motion_reduced(MotionPref::System, reduced));
        assert!(motion_reduced(MotionPref::Reduce, full));
        assert!(!motion_reduced(MotionPref::Full, saver), "«Completo» non guarda il sistema");
        assert_eq!(motion_detail(MotionPref::System, full), "Ora il sistema chiede movimento pieno.");
        assert_eq!(
            motion_detail(MotionPref::System, saver),
            "Ora il sistema chiede movimento ridotto (risparmio energetico)."
        );
        assert!(
            !motion_detail(MotionPref::Full, saver).starts_with("Ora il sistema"),
            "solo seguendo il sistema"
        );
    }

    #[test]
    fn the_server_line_names_the_host_in_use() {
        assert_eq!(
            server_detail("10.0.0.2:8080", true),
            "In uso: 10.0.0.2:8080, scelto da te. Vuoto torna al predefinito."
        );
        assert!(server_detail("music.example.org", false).contains("il predefinito"));
    }
}
