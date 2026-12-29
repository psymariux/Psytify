//! What the Home offers to everyone, whoever runs the server: the official charts and the playlists the catalogue's own
//! editors keep. The server's «recent» tracks are only what its few users have imported, so they say who runs the
//! server and not what there is to hear.
//!
//! All of them are playlists of the official catalogue, opened and played like any other
//! ([`crate::state::external::ExternalCmd`]). The identifiers are public and stable; one that disappears shows the page's
//! usual error and nothing else breaks.

use std::sync::OnceLock;

use crate::api::{SourceKind, SourcePlaylist};
use crate::locale::Locale;
use crate::search;

/// An official chart: a hundred songs, renewed by the catalogue every day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chart {
    id: u64,
    /// Where it is the chart of: «in Italia», «nel mondo».
    pub place: &'static str,
}

/// The chart of the whole world.
pub const WORLD: Chart = Chart { id: 3_155_776_842, place: "nel mondo" };

/// The charts by country (ISO 3166-1), for the listener's own.
const COUNTRIES: [(&str, Chart); 20] = [
    ("IT", Chart { id: 1_116_187_241, place: "in Italia" }),
    ("FR", Chart { id: 1_109_890_291, place: "in Francia" }),
    ("GB", Chart { id: 1_111_142_221, place: "nel Regno Unito" }),
    ("US", Chart { id: 1_313_621_735, place: "negli Stati Uniti" }),
    ("DE", Chart { id: 1_111_143_121, place: "in Germania" }),
    ("ES", Chart { id: 1_116_190_041, place: "in Spagna" }),
    ("BR", Chart { id: 1_111_141_961, place: "in Brasile" }),
    ("PT", Chart { id: 1_362_519_755, place: "in Portogallo" }),
    ("NL", Chart { id: 1_266_971_851, place: "nei Paesi Bassi" }),
    ("MX", Chart { id: 1_111_142_361, place: "in Messico" }),
    ("AR", Chart { id: 1_279_119_721, place: "in Argentina" }),
    ("CH", Chart { id: 1_313_617_925, place: "in Svizzera" }),
    ("AT", Chart { id: 1_313_615_765, place: "in Austria" }),
    ("BE", Chart { id: 1_266_968_331, place: "in Belgio" }),
    ("PL", Chart { id: 1_266_972_311, place: "in Polonia" }),
    ("SE", Chart { id: 1_313_620_305, place: "in Svezia" }),
    ("JP", Chart { id: 1_362_508_955, place: "in Giappone" }),
    ("CA", Chart { id: 1_652_248_171, place: "in Canada" }),
    ("AU", Chart { id: 1_313_616_925, place: "in Australia" }),
    ("NO", Chart { id: 1_313_619_885, place: "in Norvegia" }),
];

/// A playlist kept by the catalogue's editors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    id: u64,
    /// What it is for, short enough to be printed large.
    pub name: &'static str,
    /// Who keeps it.
    pub owner: &'static str,
}

/// The editors' playlists of the Home, in order.
pub const PICKS: [Pick; 14] = [
    Pick { id: 822_101_931, name: "Pop italiano", owner: "Filtr Italy" },
    Pick { id: 1_306_931_615, name: "Rock", owner: "Redazione rock" },
    Pick { id: 1_925_105_902, name: "Chill", owner: "Redazione atmosfere" },
    Pick { id: 8_512_471_762, name: "Anni 80", owner: "Redazione pop" },
    Pick { id: 687_945_565, name: "Dance", owner: "Redazione pop" },
    Pick { id: 1_306_085_715, name: "Lo-fi", owner: "Redazione rap" },
    Pick { id: 878_989_033, name: "Anni 90", owner: "Redazione pop" },
    Pick { id: 178_699_142, name: "Latino", owner: "Redazione latina" },
    Pick { id: 5_505_174_422, name: "Funk", owner: "Redazione soul e funk" },
    Pick { id: 5_337_198_442, name: "Alternative", owner: "Redazione alternative" },
    Pick { id: 2_265_794_682, name: "House", owner: "Redazione dance" },
    Pick { id: 4_138_401_682, name: "Blues", owner: "Redazione jazz e blues" },
    Pick { id: 1_719_648_481, name: "In palestra", owner: "Redazione rap" },
    Pick { id: 1_276_857_251, name: "Folk", owner: "Redazione folk" },
];

fn sheet(id: u64, title: &str, owner: &str) -> SourcePlaylist {
    SourcePlaylist {
        source: SourceKind::Deezer,
        id: format!("playlist/{id}"),
        title: title.to_owned(),
        owner: owner.to_owned(),
        cover_url: None,
        kind: "playlist".to_owned(),
        released_on: None,
    }
}

impl Chart {
    /// «Le più ascoltate in Italia».
    pub fn title(&self) -> String {
        format!("Le più ascoltate {}", self.place)
    }

    /// The chart as a playlist to open and to play.
    pub fn sheet(&self) -> SourcePlaylist {
        sheet(self.id, &self.title(), "Classifica ufficiale")
    }
}

impl Pick {
    /// The playlist to open and to play.
    pub fn sheet(&self) -> SourcePlaylist {
        sheet(self.id, self.name, self.owner)
    }
}

/// Which of [`PICKS`] a set is: it keeps the same colour wherever it is shown.
pub fn index_of(list: &SourcePlaylist) -> Option<usize> {
    let id = list.id.strip_prefix("playlist/").filter(|_| list.source == SourceKind::Deezer)?;
    PICKS.iter().position(|pick| pick.id.to_string() == id)
}

/// Whether a query is a playlist's whole name: «lofi» is «Lo-fi», «rock» is not «Rock Road Trip». Pure.
pub(crate) fn is_name(query: &str, name: &str) -> bool {
    search::text_match_score(query, name) >= 900
}

/// The editors' playlist with this name, to give to who searches it. Pure.
pub(crate) fn named(query: &str) -> Vec<SourcePlaylist> {
    PICKS.iter().filter(|pick| is_name(query, pick.name)).map(Pick::sheet).collect()
}

/// The chart of a country, if the catalogue keeps one.
fn chart_of(country: &str) -> Option<Chart> {
    COUNTRIES.iter().find(|(code, _)| code.eq_ignore_ascii_case(country)).map(|(_, chart)| *chart)
}

/// The countries by the city their computers keep the time of. A system in English says nothing of where it is.
const ZONES: [(&str, &[&str]); 20] = [
    ("IT", &["Europe/Rome", "Europe/San_Marino", "Europe/Vatican"]),
    ("FR", &["Europe/Paris", "Europe/Monaco"]),
    ("GB", &["Europe/London", "Europe/Belfast"]),
    (
        "US",
        &[
            "America/New_York",
            "America/Detroit",
            "America/Chicago",
            "America/Denver",
            "America/Boise",
            "America/Phoenix",
            "America/Los_Angeles",
            "America/Anchorage",
            "America/Indiana/",
            "America/Kentucky/",
            "Pacific/Honolulu",
            "US/",
        ],
    ),
    ("DE", &["Europe/Berlin", "Europe/Busingen"]),
    ("ES", &["Europe/Madrid", "Atlantic/Canary", "Africa/Ceuta"]),
    (
        "BR",
        &[
            "America/Sao_Paulo",
            "America/Bahia",
            "America/Fortaleza",
            "America/Recife",
            "America/Belem",
            "America/Manaus",
            "America/Cuiaba",
            "Brazil/",
        ],
    ),
    ("PT", &["Europe/Lisbon", "Atlantic/Madeira", "Atlantic/Azores"]),
    ("NL", &["Europe/Amsterdam"]),
    ("MX", &["America/Mexico_City", "America/Monterrey", "America/Tijuana", "America/Cancun", "Mexico/"]),
    ("AR", &["America/Argentina/", "America/Buenos_Aires"]),
    ("CH", &["Europe/Zurich"]),
    ("AT", &["Europe/Vienna"]),
    ("BE", &["Europe/Brussels"]),
    ("PL", &["Europe/Warsaw"]),
    ("SE", &["Europe/Stockholm"]),
    ("JP", &["Asia/Tokyo"]),
    (
        "CA",
        &[
            "America/Toronto",
            "America/Montreal",
            "America/Vancouver",
            "America/Edmonton",
            "America/Winnipeg",
            "America/Halifax",
            "America/Regina",
            "America/St_Johns",
            "Canada/",
        ],
    ),
    ("AU", &["Australia/"]),
    ("NO", &["Europe/Oslo"]),
];

/// The country of a time zone (`Europe/Rome`), among those with a chart. Pure.
fn country_of_zone(zone: &str) -> Option<&'static str> {
    let holds = |known: &&str| if known.ends_with('/') { zone.starts_with(known) } else { *known == zone };
    ZONES.iter().find(|(_, zones)| zones.iter().any(&holds)).map(|(country, _)| *country)
}

/// The country in a POSIX locale: `it_IT.UTF-8` is `IT`. Pure.
fn country_of_locale(locale: &str) -> Option<&str> {
    let (_, rest) = locale.split_once(['_', '-'])?;
    let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
    Some(&rest[..end]).filter(|country| country.len() == 2)
}

/// The chart nearest to the listener: that of the country the clock is set to, else of the system's language, else of the
/// interface's, else the world's. Pure.
fn nearest(zone: Option<&str>, locale: Option<&str>, interface: Locale) -> Chart {
    let by_zone = zone.and_then(country_of_zone).and_then(chart_of);
    let by_locale = || locale.and_then(country_of_locale).and_then(chart_of);
    by_zone.or_else(by_locale).unwrap_or(match interface {
        Locale::It => COUNTRIES[0].1,
        Locale::En => WORLD,
    })
}

/// [`nearest`] for this computer. It does not change while the app is open.
pub fn own_chart() -> Chart {
    static OWN: OnceLock<Chart> = OnceLock::new();
    *OWN.get_or_init(|| {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty());
        let zone = iana_time_zone::get_timezone().ok();
        nearest(zone.as_deref(), locale.as_deref(), crate::locale::get())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_country_is_where_the_clock_is_then_what_the_language_says() {
        let place = |zone, locale, interface| nearest(zone, locale, interface).place;
        assert_eq!(place(Some("Europe/Rome"), Some("en_US.UTF-8"), Locale::En), "in Italia");
        assert_eq!(place(Some("America/Argentina/Cordoba"), None, Locale::It), "in Argentina");
        assert_eq!(place(Some("Etc/UTC"), Some("fr_FR"), Locale::It), "in Francia");
        assert_eq!(place(None, Some("C.UTF-8"), Locale::It), "in Italia");
        assert_eq!(nearest(None, None, Locale::En), WORLD);
        assert_eq!(nearest(Some("Asia/Kolkata"), Some("en_IN"), Locale::En), WORLD, "no chart of its own");
        assert_eq!(WORLD.title(), "Le più ascoltate nel mondo");
        assert_eq!(country_of_locale("pt-BR"), Some("BR"));
        assert!(ZONES.iter().all(|(country, _)| chart_of(country).is_some()));
    }

    #[test]
    fn a_playlist_is_found_by_its_whole_name() {
        let names = |query: &str| named(query).into_iter().map(|list| list.title).collect::<Vec<_>>();
        assert_eq!(names("lofi"), ["Lo-fi"]);
        assert_eq!(names("ROCK"), ["Rock"]);
        assert!(names("rock and roll").is_empty() && names("ro").is_empty());
    }

    #[test]
    fn every_set_is_an_official_playlist_and_none_is_there_twice() {
        let mut ids: Vec<u64> = COUNTRIES.iter().map(|(_, chart)| chart.id).collect();
        ids.extend(PICKS.iter().map(|pick| pick.id));
        ids.push(WORLD.id);
        let all = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all);
        let sheet = PICKS[1].sheet();
        assert_eq!((sheet.source, sheet.id.as_str()), (SourceKind::Deezer, "playlist/1306931615"));
        assert_eq!(index_of(&sheet), Some(1));
        assert_eq!(index_of(&WORLD.sheet()), None);
        assert!(PICKS.iter().all(|pick| pick.name.chars().count() <= 14), "it is printed large");
    }
}
