//! The world the window is in, and its light (D-057). Two choices of the owner live here, both frontend preferences
//! in `config.json` (`SettingsCmd::SaveUiPrefs`): the light (Impostazioni › Aspetto › Luce, [`LIGHT_KEY`]) and the
//! house, Psytify's own world (› Colore di casa, [`HOUSE_KEY`]). A page about a record enters that record's world
//! ([`enter`]); every other page is at home.
//!
//! All of it is read at draw time through `theme::md`, so no component is forked per world or per light. A change
//! redraws every window once. The schemes of every world under every light are built once, on first use.

use std::cell::Cell;
use std::sync::OnceLock;

use gpui::{App, Entity};
use psytify_design::identity::world::{Light, Planes, WORLDS, World, by_key};
use psytify_design::m3::Scheme;
use serde_json::{Map, Value};

use crate::core_model::{Changed, CoreModel};

/// The light, among the frontends' keys of `config.json`.
pub const LIGHT_KEY: &str = "light";
/// The house, among the same keys.
pub const HOUSE_KEY: &str = "world";
/// The keys before D-057: a black window chosen then stays black, and a colour chosen then stays.
const OLD_STYLE_KEY: &str = "style";
const OLD_ACCENT_KEY: &str = "accent";

/// In the order of the menu.
pub const LIGHTS: [Light; 3] = [Light::Day, Light::Night, Light::Black];
/// Every light a thing can be drawn in: the listener's three, and the full one.
const EVERY: [Light; 4] = [Light::Day, Light::Night, Light::Black, Light::Full];

// The window is drawn on one thread, and tests run in many: each keeps its own.
thread_local! {
    static LIGHT: Cell<Light> = const { Cell::new(Light::Day) };
    /// The night used last: lacquer, or true black.
    static NIGHT: Cell<Light> = const { Cell::new(Light::Night) };
    static HOUSE: Cell<usize> = const { Cell::new(0) };
    static ROOM: Cell<Option<usize>> = const { Cell::new(None) };
    /// The world fills the window: the full screen by day, and the yearly story whatever the light chosen.
    static LIT: Cell<bool> = const { Cell::new(false) };
    /// A clip has the whole window: what lies over it is drawn as by night, whatever the light chosen.
    static DIM: Cell<bool> = const { Cell::new(false) };
}

const fn light_key(light: Light) -> &'static str {
    match light {
        Light::Day => "day",
        Light::Night => "night",
        Light::Black => "black",
        Light::Full => "full",
    }
}

pub const fn light_label(light: Light) -> &'static str {
    match light {
        Light::Day => "Giorno",
        Light::Night => "Notte",
        Light::Black => "Notte OLED",
        Light::Full => "Pieno",
    }
}

/// The row's explanation.
pub const fn light_detail(light: Light) -> &'static str {
    match light {
        Light::Day => "Porcellana chiara: il colore sta sulle cose e riempie lo schermo intero.",
        Light::Night => "Lacca nera e calda: il colore è solo dove cade la luce.",
        Light::Black => "Come la notte, ma con il nero vero: consuma meno sugli schermi OLED.",
        Light::Full => "",
    }
}

fn read<'a>(ui: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    ui.get(key).and_then(Value::as_str)
}

/// The saved light, day when missing or unknown.
pub fn saved_light(ui: &Map<String, Value>) -> Light {
    match read(ui, LIGHT_KEY) {
        Some(key) => LIGHTS.into_iter().find(|light| light_key(*light) == key).unwrap_or_default(),
        None if read(ui, OLD_STYLE_KEY) == Some("amoled") => Light::Black,
        None => Light::Day,
    }
}

/// The keys to save for a light.
pub fn light_prefs(light: Light) -> Map<String, Value> {
    Map::from_iter([(LIGHT_KEY.to_owned(), Value::String(light_key(light).to_owned()))])
}

/// The saved house (index in [`WORLDS`]), Psytify's kaki when missing or unknown.
pub fn saved_house(ui: &Map<String, Value>) -> usize {
    read(ui, HOUSE_KEY).or_else(|| read(ui, OLD_ACCENT_KEY)).and_then(by_key).unwrap_or(0)
}

/// The keys to save for a house.
pub fn house_prefs(house: usize) -> Map<String, Value> {
    let key = WORLDS.get(house).unwrap_or(&WORLDS[0]).key;
    Map::from_iter([(HOUSE_KEY.to_owned(), Value::String(key.to_owned()))])
}

/// The light in effect.
pub fn light() -> Light {
    LIGHT.get()
}

/// The light things are drawn in now: the owner's, or the one of the moment.
fn in_effect() -> Light {
    match light() {
        Light::Day if DIM.get() => NIGHT.get(),
        chosen if DIM.get() => chosen,
        _ if is_full() => Light::Full,
        chosen => chosen,
    }
}

/// Whether things are light with dark text, or dark with light text.
pub fn is_day() -> bool {
    matches!(in_effect(), Light::Day | Light::Full)
}

/// The lights go down for a clip in the whole window, and come back; `true` if it changed.
pub fn dim(down: bool) -> bool {
    DIM.replace(down) != down
}

/// Whether the world fills the window.
pub fn is_full() -> bool {
    LIT.get()
}

/// The world fills the window, or the light the owner chose comes back; `true` if it changed.
pub fn show_full(full: bool) -> bool {
    LIT.replace(full) != full
}

/// The light the switch in the title bar turns to: the night the listener last had, or the day.
pub fn other_light() -> Light {
    if light() == Light::Day { NIGHT.get() } else { Light::Day }
}

/// The index of the world the window is in: the page's, or the house.
pub fn current_ix() -> usize {
    ROOM.get().unwrap_or_else(|| HOUSE.get())
}

/// The index of Psytify's own world, as the owner chose it.
pub fn house_ix() -> usize {
    HOUSE.get()
}

/// A world by index, the first one when out of range.
pub fn of(ix: usize) -> &'static World {
    WORLDS.get(ix).unwrap_or(&WORLDS[0])
}

/// Everything a component paints with: the roles and the planes of one world under one light.
pub struct Look {
    pub scheme: Scheme,
    pub planes: Planes,
}

fn looks() -> &'static [Look] {
    static TABLE: OnceLock<Vec<Look>> = OnceLock::new();
    TABLE.get_or_init(|| {
        WORLDS
            .iter()
            .flat_map(|world| {
                EVERY.map(|light| Look { scheme: world.scheme(light), planes: world.planes(light) })
            })
            .collect()
    })
}

fn look_under(world: usize, light: Light) -> &'static Look {
    let light = EVERY.iter().position(|known| *known == light).unwrap_or(0);
    let table = looks();
    table.get(world * EVERY.len() + light).unwrap_or(&table[0])
}

/// A world under every light, for the tests that look at them all.
#[cfg(test)]
pub fn looks_of(world: usize) -> impl Iterator<Item = &'static Look> {
    EVERY.into_iter().map(move |light| look_under(world, light))
}

/// The world the window is in, under the light in effect.
pub fn look() -> &'static Look {
    look_of(current_ix())
}

/// Another world under the light in effect: the player is in the song's.
pub fn look_of(world: usize) -> &'static Look {
    look_under(world, in_effect())
}

/// A world in full light, whatever the light of the window: the head of a page, the pool round the turntable.
pub fn lit_of(world: usize) -> &'static Look {
    look_under(world, Light::Full)
}

/// [`lit_of`] the world the window is in.
pub fn lit() -> &'static Look {
    lit_of(current_ix())
}

/// The Material roles of the world the window is in, under the light in effect.
pub fn scheme() -> &'static Scheme {
    &look().scheme
}

/// What things are made of, in the world the window is in.
pub fn planes() -> &'static Planes {
    &look().planes
}

/// The room takes a record's world (`None`: back home); `true` if it changed.
pub fn enter(world: Option<usize>) -> bool {
    let before = current_ix();
    ROOM.set(world);
    before != current_ix()
}

/// Applies a light to the whole app: every window redraws once, the cached views included.
pub fn apply_light(light: Light, cx: &mut App) {
    if set_light(light) {
        cx.refresh_windows();
    }
}

/// Sets the light; `true` if it changed.
fn set_light(light: Light) -> bool {
    if light != Light::Day {
        NIGHT.set(light);
    }
    LIGHT.replace(light) != light
}

/// Applies a house to the whole app.
pub fn apply_house(house: usize, cx: &mut App) {
    if HOUSE.replace(house) != house {
        cx.refresh_windows();
    }
}

/// The saved choices before the first draw, then live at every publication of the settings.
pub fn follow(core: &Entity<CoreModel>, cx: &mut App) {
    let ui = &core.read(cx).snapshot().settings.ui;
    set_light(saved_light(ui));
    HOUSE.set(saved_house(ui));
    cx.subscribe(core, |core, changed: &Changed, cx| {
        if changed.settings {
            let snapshot = core.read(cx).snapshot();
            let (light, house) = (saved_light(&snapshot.settings.ui), saved_house(&snapshot.settings.ui));
            apply_light(light, cx);
            apply_house(house, cx);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(key: &str, value: &str) -> Map<String, Value> {
        Map::from_iter([(key.to_owned(), Value::String(value.to_owned()))])
    }

    #[test]
    fn the_light_round_trips_and_day_is_the_default() {
        assert_eq!(saved_light(&Map::new()), Light::Day);
        assert_eq!(saved_light(&ui(LIGHT_KEY, "alba")), Light::Day, "an unknown value");
        for light in LIGHTS {
            assert_eq!(saved_light(&light_prefs(light)), light);
        }
    }

    #[test]
    fn a_choice_made_before_the_worlds_is_kept() {
        assert_eq!(saved_light(&ui(OLD_STYLE_KEY, "amoled")), Light::Black);
        assert_eq!(saved_light(&ui(OLD_STYLE_KEY, "material")), Light::Day);
        assert_eq!(of(saved_house(&ui(OLD_ACCENT_KEY, "azure"))).label, "Cielo");
        assert_eq!(saved_house(&ui(OLD_ACCENT_KEY, "cover")), 0);
    }

    #[test]
    fn the_house_round_trips() {
        assert_eq!(saved_house(&Map::new()), 0);
        for house in 0..WORLDS.len() {
            assert_eq!(saved_house(&house_prefs(house)), house);
        }
    }

    #[test]
    fn a_record_page_enters_its_world_and_leaves_it() {
        assert_eq!(current_ix(), 0);
        assert!(!enter(Some(0)), "the same colour as home");
        let home = planes().room;
        assert!(enter(Some(3)));
        assert_eq!((scheme().primary, lit().planes.room), (of(3).accent, of(3).ground));
        assert_eq!(planes().room, home, "the window itself stays quiet");
        assert!(enter(None));
        assert_eq!(scheme().primary, of(house_ix()).accent);
    }

    #[test]
    fn the_switch_goes_back_to_the_night_used_last() {
        assert_eq!(other_light(), Light::Night);
        set_light(Light::Black);
        assert_eq!(other_light(), Light::Day);
        set_light(Light::Day);
        assert_eq!(other_light(), Light::Black);
    }

    #[test]
    fn full_light_covers_the_night_and_leaves_the_choice() {
        set_light(Light::Black);
        assert!(show_full(true) && !show_full(true));
        assert_eq!(planes().room, of(current_ix()).ground);
        assert_eq!((light(), other_light()), (Light::Black, Light::Day));
        assert!(show_full(false) && !is_day());
        set_light(Light::Day);
        assert!(show_full(true) && planes().room == of(current_ix()).ground);
        assert!(show_full(false) && is_day());
    }

    #[test]
    fn the_lights_go_down_for_a_clip_and_come_back() {
        set_light(Light::Black);
        set_light(Light::Day);
        show_full(true);
        assert!(dim(true) && !dim(true));
        assert!(
            !is_day() && planes().room == of(current_ix()).planes(Light::Black).room,
            "the night used last"
        );
        assert_eq!(light(), Light::Day, "the choice stays");
        assert!(dim(false) && is_day());
        show_full(false);
    }

    #[test]
    fn by_night_the_room_is_the_same_everywhere() {
        LIGHT.set(Light::Night);
        let home = planes().room;
        enter(Some(6));
        assert_eq!(planes().room, home);
        assert_eq!(scheme().primary, of(6).glow);
        enter(None);
        LIGHT.set(Light::Day);
    }
}
