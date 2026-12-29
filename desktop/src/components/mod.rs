//! The components of the desktop. Each has its states (rest, hover, pressed, focus, disabled, selected, playing) and
//! takes colours and measures from the tokens only (`theme::md`, `identity::lacquer`).

pub mod auth_kit;
pub mod badge;
pub mod button;
pub mod card;
pub mod collage;
pub mod control;
pub mod frame;
pub mod groove;
pub mod heart;
pub mod icon_button;
pub mod indicators;
pub mod list_row;
pub mod menu;
pub mod navigation;
pub mod overlay;
pub mod page_header;
pub mod person_row;
pub mod playing_spot;
pub mod poster;
pub mod press;
pub mod progress;
pub mod queue_row;
pub mod quick_tile;
pub mod record;
pub mod search_field;
pub mod section;
pub mod segments;
pub mod select;
pub mod separator;
pub mod setting_row;
pub mod shelf;
pub mod shortcut;
pub mod slider;
pub mod source_row;
pub mod swatches;
pub mod tile;
pub mod toggle;
pub mod tooltip;
pub mod track_row;
pub mod turntable;

pub use button::Button;
pub use control::Preview;
pub use icon_button::IconButton;
