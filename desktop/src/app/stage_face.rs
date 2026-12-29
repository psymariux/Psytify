//! What the full screen shows (D-057): the turntable beside the words, the music video of the song in its place, or the
//! whole table in three dimensions. The choice is the listener's and is kept in the settings; a song without a video, or
//! a computer without the scene, shows the turntable, and the choice waits.

use serde_json::{Map, Value};

/// The key of the choice in the interface's own settings.
const KEY: &str = "stage";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Table,
    Clip,
    Scene,
}

impl Face {
    pub const ALL: [Self; 3] = [Self::Table, Self::Clip, Self::Scene];

    pub fn label(self) -> &'static str {
        match self {
            Self::Table => "Normale",
            Self::Clip => "Videoclip",
            Self::Scene => "Scena 3D",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Clip => "clip",
            Self::Scene => "scene",
        }
    }

    /// The saved choice: the turntable when there is none, or when it is not one of these.
    pub fn saved(ui: &Map<String, Value>) -> Self {
        let key = ui.get(KEY).and_then(Value::as_str);
        Self::ALL.into_iter().find(|face| Some(face.key()) == key).unwrap_or_default()
    }

    /// The keys to save for a choice.
    pub fn prefs(self) -> Map<String, Value> {
        Map::from_iter([(KEY.to_owned(), Value::String(self.key().to_owned()))])
    }

    /// Whether this face can be shown, for a song whose clip is on offer or not.
    pub fn possible(self, clip: bool) -> bool {
        match self {
            Self::Table => true,
            Self::Clip => clip,
            Self::Scene => crate::scene::offered(),
        }
    }

    /// The face on the stage when this one is the listener's choice.
    pub fn shown(self, clip: bool) -> Self {
        if self.possible(clip) { self } else { Self::Table }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_round_trips_and_starts_from_the_turntable() {
        assert_eq!(Face::saved(&Map::new()), Face::Table);
        for face in Face::ALL {
            assert_eq!(Face::saved(&face.prefs()), face);
        }
        let odd = Map::from_iter([(KEY.to_owned(), Value::from(3))]);
        assert_eq!(Face::saved(&odd), Face::Table);
    }

    #[test]
    fn a_song_without_a_clip_shows_the_turntable() {
        assert_eq!(Face::Clip.shown(false), Face::Table);
        assert_eq!(Face::Clip.shown(true), Face::Clip);
        assert_eq!(
            Face::Table.shown(true),
            Face::Table,
            "a clip on offer does not take the table's place by itself"
        );
        assert_eq!(Face::Scene.shown(false) == Face::Scene, crate::scene::offered());
    }
}
