//! Localisation: the language of the interface. The default is Italian; English is added as a second.
//! Each string key returns the right text for the active locale through [`t`].

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

static ACTIVE: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    #[default]
    It,
    En,
}

impl Locale {
    pub const ALL: [Self; 2] = [Self::It, Self::En];

    pub fn label(self) -> &'static str {
        match self {
            Self::It => "Italiano",
            Self::En => "English",
        }
    }

    fn index(self) -> u8 {
        match self {
            Self::It => 0,
            Self::En => 1,
        }
    }

    fn from_index(i: u8) -> Self {
        match i {
            1 => Self::En,
            _ => Self::It,
        }
    }
}

pub fn set(locale: Locale) {
    ACTIVE.store(locale.index(), Ordering::Relaxed);
}

pub fn get() -> Locale {
    Locale::from_index(ACTIVE.load(Ordering::Relaxed))
}

macro_rules! strings {
    ( $( $key:ident => ($it:expr, $en:expr) ),* $(,)? ) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(non_camel_case_types)]
        pub enum S {
            $( $key, )*
        }

        impl S {
            pub fn get(self, locale: Locale) -> &'static str {
                match (self, locale) {
                    $( (Self::$key, Locale::It) => $it, )*
                    $( (Self::$key, Locale::En) => $en, )*
                }
            }
        }
    };
}

strings! {
    // ── Navigation ──────────────────────────────────────────────────────
    nav_home            => ("Home", "Home"),
    nav_search          => ("Cerca", "Search"),
    nav_library         => ("Libreria", "Library"),
    nav_news            => ("Novità", "What's New"),
    nav_downloads       => ("Scaricati", "Downloads"),
    nav_jam             => ("Jam", "Jam"),
    nav_dj              => ("DJ", "DJ"),
    nav_friends         => ("Amici", "Friends"),
    nav_settings        => ("Impostazioni", "Settings"),

    // ── Track menu ──────────────────────────────────────────────────────
    menu_play           => ("Riproduci", "Play"),
    menu_play_next      => ("Riproduci subito dopo", "Play Next"),
    menu_enqueue        => ("Aggiungi alla coda", "Add to Queue"),
    menu_radio          => ("Avvia radio", "Start Radio"),
    menu_like           => ("Salva nei brani che ti piacciono", "Save to Liked Songs"),
    menu_unlike         => ("Rimuovi dai brani che ti piacciono", "Remove from Liked Songs"),
    menu_add_playlist   => ("Aggiungi a una playlist", "Add to Playlist"),
    menu_remove_playlist => ("Togli da questa playlist", "Remove from Playlist"),
    menu_new_playlist   => ("Nuova playlist…", "New Playlist…"),
    menu_go_artist      => ("Vai all'artista", "Go to Artist"),
    menu_go_album       => ("Vai all'album", "Go to Album"),
    menu_follow         => ("Segui l'artista", "Follow Artist"),
    menu_unfollow       => ("Smetti di seguire", "Unfollow"),
    menu_exclude_taste  => ("Escludi dal profilo dei gusti", "Exclude from Taste Profile"),
    menu_include_taste  => ("Includi nel profilo dei gusti", "Include in Taste Profile"),
    menu_copy           => ("Copia titolo e artista", "Copy Title and Artist"),
    menu_download_as    => ("Scarica in…", "Download As…"),
    menu_remove_download => ("Rimuovi dai download", "Remove Download"),
    menu_back           => ("Indietro", "Back"),

    // ── Common ──────────────────────────────────────────────────────────
    copied              => ("Copiato negli appunti", "Copied to Clipboard"),
    retry               => ("Riprova", "Retry"),
    cancel              => ("Annulla", "Cancel"),
    save                => ("Salva", "Save"),
    close               => ("Chiudi", "Close"),
    confirm             => ("Conferma", "Confirm"),
    delete              => ("Elimina", "Delete"),
    loading             => ("Caricamento…", "Loading…"),

    // ── Player / queue ──────────────────────────────────────────────────
    queue               => ("Coda", "Queue"),
    now_playing         => ("In riproduzione", "Now Playing"),
    next_in_queue       => ("Prossimo nella coda", "Next in Queue"),
    queue_added         => ("aggiunto alla coda", "added to queue"),
    play_next_notice    => ("suonerà subito dopo", "will play next"),

    // ── Search / explore ────────────────────────────────────────────────
    search_placeholder  => ("Cerca nel catalogo", "Search the catalog"),
    explore             => ("Esplora", "Explore"),
    explore_genres      => ("Esplora generi e mood", "Explore Genres & Moods"),

    // ── Library ─────────────────────────────────────────────────────────
    liked_songs         => ("Brani che ti piacciono", "Liked Songs"),
    playlists           => ("Playlist", "Playlists"),
    albums              => ("Album", "Albums"),
    artists             => ("Artisti", "Artists"),
    songs               => ("Brani", "Songs"),
    sort_recent         => ("Più recenti", "Most Recent"),
    sort_alpha           => ("Ordine alfabetico", "Alphabetical"),

    // ── Settings ────────────────────────────────────────────────────────
    settings_account    => ("Account", "Account"),
    settings_playback   => ("Riproduzione", "Playback"),
    settings_quality    => ("Qualità audio", "Audio Quality"),
    settings_equalizer  => ("Equalizzatore", "Equalizer"),
    settings_downloads  => ("Download", "Downloads"),
    settings_social     => ("Social", "Social"),
    settings_language   => ("Lingua", "Language"),
    settings_about      => ("Informazioni", "About"),
    settings_discord    => ("Presenza Discord", "Discord Presence"),
    settings_video      => ("Videoclip al posto della copertina", "Video Clip Instead of Cover"),
    settings_autoplay   => ("Autoplay", "Autoplay"),

    // ── Sign-in ─────────────────────────────────────────────────────────
    sign_in             => ("Accedi a Psytify", "Sign in to Psytify"),
    sign_out            => ("Esci", "Sign Out"),

    // ── Friends / social ────────────────────────────────────────────────
    friends_title       => ("Amici", "Friends"),
    friend_requests     => ("Richieste di amicizia", "Friend Requests"),
    add_friend          => ("Aggiungi amico", "Add Friend"),

    // ── Playlist dialog ─────────────────────────────────────────────────
    new_playlist_title  => ("Nuova playlist", "New Playlist"),
    playlist_name       => ("Nome della playlist", "Playlist Name"),
    playlist_public     => ("Pubblica", "Public"),

    // ── Downloads ───────────────────────────────────────────────────────
    download_prefix     => ("Scarica", "Download"),

    // ── DJ ──────────────────────────────────────────────────────────────
    dj_title            => ("Psytify DJ", "Psytify DJ"),
    dj_subtitle         => ("Il tuo DJ personale", "Your Personal DJ"),
    dj_start            => ("Avvia", "Start"),

    // ── Wrapped ─────────────────────────────────────────────────────────
    wrapped_title       => ("Psytify Wrapped", "Psytify Wrapped"),
    wrapped_share       => ("Condividi il tuo Wrapped", "Share Your Wrapped"),
    wrapped_playlist    => ("Salva come playlist", "Save as Playlist"),

    // ── Onboarding ──────────────────────────────────────────────────────
    onboarding_welcome  => ("Benvenuto su Psytify", "Welcome to Psytify"),
    onboarding_language => ("Scegli la lingua", "Choose Your Language"),
    onboarding_continue => ("Continua", "Continue"),

    // ── Notices ─────────────────────────────────────────────────────────
    notice_added_to     => ("aggiunto a", "added to"),
    notice_already_in   => ("è già in", "is already in"),
}

/// Returns the text for the given string key in the active locale.
pub fn t(key: S) -> &'static str {
    key.get(get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_round_trips() {
        for locale in Locale::ALL {
            assert_eq!(Locale::from_index(locale.index()), locale);
        }
    }

    #[test]
    fn every_key_has_both_translations() {
        use std::collections::HashSet;
        let keys = [
            S::nav_home,
            S::nav_search,
            S::nav_library,
            S::nav_news,
            S::nav_downloads,
            S::nav_jam,
            S::nav_dj,
            S::nav_friends,
            S::nav_settings,
            S::menu_play,
            S::menu_play_next,
            S::menu_enqueue,
            S::menu_radio,
            S::menu_like,
            S::menu_unlike,
            S::menu_add_playlist,
            S::menu_remove_playlist,
            S::menu_new_playlist,
            S::menu_go_artist,
            S::menu_go_album,
            S::menu_follow,
            S::menu_unfollow,
            S::menu_exclude_taste,
            S::menu_include_taste,
            S::menu_copy,
            S::menu_download_as,
            S::menu_remove_download,
            S::menu_back,
            S::copied,
            S::retry,
            S::cancel,
            S::save,
            S::close,
            S::confirm,
            S::delete,
            S::loading,
            S::queue,
            S::now_playing,
            S::next_in_queue,
            S::queue_added,
            S::play_next_notice,
            S::search_placeholder,
            S::explore,
            S::explore_genres,
            S::liked_songs,
            S::playlists,
            S::albums,
            S::artists,
            S::songs,
            S::sort_recent,
            S::sort_alpha,
            S::settings_account,
            S::settings_playback,
            S::settings_quality,
            S::settings_equalizer,
            S::settings_downloads,
            S::settings_social,
            S::settings_language,
            S::settings_about,
            S::settings_discord,
            S::settings_video,
            S::settings_autoplay,
            S::sign_in,
            S::sign_out,
            S::friends_title,
            S::friend_requests,
            S::add_friend,
            S::new_playlist_title,
            S::playlist_name,
            S::playlist_public,
            S::download_prefix,
            S::dj_title,
            S::dj_subtitle,
            S::dj_start,
            S::wrapped_title,
            S::wrapped_share,
            S::wrapped_playlist,
            S::onboarding_welcome,
            S::onboarding_language,
            S::onboarding_continue,
            S::notice_added_to,
            S::notice_already_in,
        ];
        let mut seen = HashSet::new();
        for key in keys {
            assert!(seen.insert(key), "duplicate key: {key:?}");
            let it = key.get(Locale::It);
            let en = key.get(Locale::En);
            assert!(!it.is_empty(), "{key:?} has empty Italian text");
            assert!(!en.is_empty(), "{key:?} has empty English text");
        }
    }

    #[test]
    fn each_locale_has_its_own_text_and_index() {
        // The active locale is process-global and `CoreState::new` sets it from other tests running in
        // parallel, so this test reads texts per locale and never changes the global.
        assert_eq!(S::nav_home.get(Locale::En), "Home");
        assert_eq!(S::nav_search.get(Locale::En), "Search");
        assert_eq!(S::nav_search.get(Locale::It), "Cerca");
        for locale in Locale::ALL {
            assert_eq!(Locale::from_index(locale.index()), locale);
        }
    }

    #[test]
    fn serde_round_trip() {
        let json = serde_json::to_string(&Locale::En).unwrap();
        assert_eq!(json, "\"en\"");
        let back: Locale = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Locale::En);
        let it: Locale = serde_json::from_str("\"it\"").unwrap();
        assert_eq!(it, Locale::It);
    }
}
