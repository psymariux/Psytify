//! Material Symbols icons (Google, Apache-2.0; the set the reference design embeds as `SimpIcons`), as SVG files in
//! `design/assets/icons/material/` painted as a mask in the text colour. [`Icon`] draws one; [`for_sprite`]
//! maps the old pixel icon names, so every `PixelSprite` icon of the kit draws its Material glyph.
//! Generated from the the reference design `ui/icon/*.kt` builders (path data only); see THIRD_PARTY_NOTICES.md.

use gpui::{App, Bounds, Hsla, IntoElement, Pixels, RenderOnce, SharedString, Styled, Window, canvas};

use crate::theme::dp;

/// One icon: its cache key (static, no allocation per frame) and the SVG bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    key: &'static str,
    data: &'static [u8],
}

macro_rules! glyphs {
    ($($konst:ident => $file:literal,)*) => {
        $(
            pub const $konst: Glyph = Glyph {
                key: concat!("md-icon/", $file),
                data: include_bytes!(concat!("../../../design/assets/icons/material/", $file, ".svg")),
            };
        )*
        #[cfg(test)]
        pub const ALL: &[Glyph] = &[$($konst,)*];
    };
}

glyphs! {
    ADD => "add",
    ADD_CIRCLE_OUTLINE => "add_circle_outline",
    ALBUM => "album",
    ARROW_BACK_IOS_NEW => "arrow_back_ios_new",
    ARROW_FORWARD_IOS => "arrow_forward_ios",
    ARROW_OUTWARD => "arrow_outward",
    AV_TIMER => "av_timer",
    CHECK => "check",
    CHECK_CIRCLE => "check_circle",
    CLOSE => "close",
    CLOUD_OFF => "cloud_off",
    CONTENT_COPY => "content_copy",
    CROP_SQUARE => "crop_square",
    DELETE => "delete",
    DOWNLOAD => "download",
    DOWNLOAD_FOR_OFFLINE => "download_for_offline",
    DOWNLOADING => "downloading",
    DRAG_HANDLE => "drag_handle",
    EDIT => "edit",
    ERROR => "error",
    EXPLICIT => "explicit",
    FAVORITE => "favorite",
    FAVORITE_BORDER => "favorite_border",
    FORMAT_LIST_BULLETED => "format_list_bulleted",
    GRID_VIEW => "grid_view",
    FULLSCREEN => "fullscreen",
    FULLSCREEN_EXIT => "fullscreen_exit",
    GRAPHIC_EQ => "graphic_eq",
    GROUPS => "groups",
    HEADPHONES => "headphones",
    HISTORY => "history",
    HOME => "home",
    INFO => "info",
    INSIGHTS => "insights",
    KEYBOARD => "keyboard",
    KEYBOARD_ARROW_DOWN => "keyboard_arrow_down",
    LEFT_PANEL_CLOSE => "left_panel_close",
    LEFT_PANEL_OPEN => "left_panel_open",
    LIBRARY_MUSIC => "library_music",
    LOGOUT => "logout",
    LYRICS => "lyrics",
    MORE_VERT => "more_vert",
    MOVIE => "movie",
    MUSIC_NOTE => "music_note",
    NOTIFICATIONS => "notifications",
    OPEN_IN_FULL => "open_in_full",
    OPEN_IN_NEW => "open_in_new",
    PALETTE => "palette",
    PAUSE => "pause",
    PAUSE_CIRCLE => "pause_circle",
    PEOPLE_ALT => "people_alt",
    PERSON => "person",
    PERSON_ADD => "person_add",
    PICTURE_IN_PICTURE_ALT => "picture_in_picture_alt",
    PLAY_ARROW => "play_arrow",
    PLAY_CIRCLE => "play_circle",
    PLAYLIST_ADD => "playlist_add",
    PUSH_PIN => "push_pin",
    QUEUE_MUSIC => "queue_music",
    REFRESH => "refresh",
    REMOVE => "remove",
    REPEAT => "repeat",
    REPEAT_ONE => "repeat_one",
    SEARCH => "search",
    SENSORS => "sensors",
    SETTINGS => "settings",
    SHARE => "share",
    SHUFFLE => "shuffle",
    SKIP_NEXT => "skip_next",
    SKIP_PREVIOUS => "skip_previous",
    SORT => "sort",
    SPEAKER => "speaker",
    STAR => "star",
    STAR_BORDER => "star_border",
    TRENDING_UP => "trending_up",
    TUNE => "tune",
    UPDATE => "update",
    VOLUME_DOWN => "volume_down",
    VOLUME_OFF => "volume_off",
    VOLUME_UP => "volume_up",
}

/// The Material glyph that replaces a pixel icon sprite (`psytify_design::sprite::ICON_*`); `None` for the
/// sprites that are not icons (mascot, equaliser, loader, placeholders).
pub fn for_sprite(name: &str) -> Option<Glyph> {
    Some(match name {
        "icon_play" | "icon_play_pause" => PLAY_ARROW,
        "icon_pause" => PAUSE,
        "icon_next" => SKIP_NEXT,
        "icon_previous" => SKIP_PREVIOUS,
        "icon_shuffle" => SHUFFLE,
        "icon_repeat" => REPEAT,
        "icon_repeat_one" => REPEAT_ONE,
        "icon_heart" => FAVORITE_BORDER,
        "icon_heart_fill" | "icon_heart_half" => FAVORITE,
        "icon_download" => DOWNLOAD,
        "icon_downloaded" => DOWNLOAD_FOR_OFFLINE,
        "icon_download_busy" => DOWNLOADING,
        "icon_queue" => QUEUE_MUSIC,
        "icon_search" | "icon_search_fill" => SEARCH,
        "icon_home" | "icon_home_fill" => HOME,
        "icon_library" | "icon_library_fill" => LIBRARY_MUSIC,
        "icon_more" => MORE_VERT,
        "icon_close" | "icon_window_close" => CLOSE,
        "icon_check" => CHECK,
        "icon_chevron_left" => ARROW_BACK_IOS_NEW,
        "icon_chevron_right" => ARROW_FORWARD_IOS,
        "icon_chevron_down" => KEYBOARD_ARROW_DOWN,
        "icon_plus" => ADD,
        "icon_volume" => VOLUME_UP,
        "icon_volume_low" => VOLUME_DOWN,
        "icon_mute" => VOLUME_OFF,
        "icon_lyrics" => LYRICS,
        "icon_focus" => OPEN_IN_FULL,
        "icon_fullscreen" => FULLSCREEN,
        "icon_fullscreen_exit" => FULLSCREEN_EXIT,
        "icon_minimize" => REMOVE,
        "icon_maximize" => CROP_SQUARE,
        "icon_settings" | "icon_settings_fill" => SETTINGS,
        "icon_account" => PERSON,
        "icon_people" | "icon_people_fill" => PEOPLE_ALT,
        "icon_people_live" => GROUPS,
        "icon_bell" | "icon_bell_fill" | "icon_bell_ring" => NOTIFICATIONS,
        "icon_radio" => SENSORS,
        "icon_edit" => EDIT,
        "icon_trash" => DELETE,
        "icon_copy" => CONTENT_COPY,
        "icon_keyboard" => KEYBOARD,
        "icon_video" => MOVIE,
        "icon_grip" => DRAG_HANDLE,
        "icon_list" => FORMAT_LIST_BULLETED,
        "icon_note" => MUSIC_NOTE,
        "icon_moon" => AV_TIMER,
        "icon_sparkle" => INSIGHTS,
        "icon_chart" => TRENDING_UP,
        "icon_equalizer" => GRAPHIC_EQ,
        "icon_user_plus" => PERSON_ADD,
        _ => return None,
    })
}

/// Paints `glyph` in `bounds` with `color` (a mask: the SVG's own colours are ignored).
pub fn paint(glyph: Glyph, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window, cx: &App) {
    let _ = window.paint_svg(
        bounds,
        SharedString::new_static(glyph.key),
        Some(glyph.data),
        gpui::TransformationMatrix::unit(),
        color,
        cx,
    );
}

/// An icon `size` dp square (24 by default) in a colour.
#[derive(IntoElement)]
pub struct Icon {
    glyph: Glyph,
    size: f32,
    color: Hsla,
}

impl Icon {
    pub fn new(glyph: Glyph, color: Hsla) -> Self {
        Self { glyph, size: 24.0, color }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self { glyph, size, color } = self;
        canvas(|_, _, _| (), move |bounds, (), window, cx| paint(glyph, bounds, color, window, cx))
            .flex_none()
            .size(dp(size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_an_svg_and_every_pixel_icon_has_one() {
        for glyph in ALL {
            assert!(glyph.data.starts_with(b"<svg"), "{}", glyph.key);
        }
        for name in psytify_design::sprite::ALL_NAMES.iter().filter(|n| n.starts_with("icon_")) {
            assert!(for_sprite(name).is_some(), "{name}");
        }
    }
}
