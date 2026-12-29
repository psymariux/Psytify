//! The tile of a set of the official catalogue (an album, a playlist), the same on the Home, in the search and wherever
//! one is offered: a click opens it, the key plays it. A playlist kept by an editor has no picture of its own: it is a
//! sleeve printed with its name, in the colour of its place in the row.

use gpui::{ClickEvent, Context, ElementId, Entity, EventEmitter, SharedString};
use psytify_core::api::SourcePlaylist;
use psytify_core::command::ExternalCmd;

use super::{ContextMenu, ContextMenuKind, PageEvent};
use crate::components::tile::{AlbumTile, Printed};
use crate::core_model::CoreModel;

/// The words under a tile, and its picture.
pub struct Label {
    pub title: SharedString,
    pub detail: SharedString,
    pub cover_url: Option<SharedString>,
}

/// The world the sleeve at `position` of a row is printed in: one each, none the table's own. Pure but for the house.
pub fn printed_world(position: usize) -> usize {
    world_of(position, crate::world::house_ix())
}

/// The world of one of the Home's editorial playlists: the same on its tile, in the search and on its page.
pub fn pick_world(release: &SourcePlaylist) -> Option<usize> {
    psytify_core::editorial::index_of(release).map(printed_world)
}

fn world_of(position: usize, house: usize) -> usize {
    /// Warm and cold in turn, so two next to each other are never alike.
    const ORDER: [usize; 9] = [1, 5, 3, 7, 9, 4, 8, 2, 6];
    let world = ORDER[position % ORDER.len()];
    // The house's place is taken by the one left out.
    if world == house { 0 } else { world }
}

pub fn release_tile<V: EventEmitter<PageEvent>>(
    id: impl Into<ElementId>,
    release: &SourcePlaylist,
    label: Label,
    (position, side): (usize, f32),
    core: &Entity<CoreModel>,
    cx: &mut Context<V>,
) -> AlbumTile {
    let (open, play, menu) = (release.clone(), release.clone(), release.clone());
    let core = core.clone();
    let tile = AlbumTile::new(id, label.title.clone(), label.detail).side(side);
    let tile = match label.cover_url {
        Some(cover) => tile.cover_url(Some(cover)),
        None => tile.printed(Printed {
            world: pick_world(release).unwrap_or_else(|| printed_world(position)),
            title: label.title,
            faces: Vec::new(),
        }),
    };
    tile.on_play(move |_, _, cx| {
        core.read(cx).external(ExternalCmd::PlayRelease { playlist: play.clone(), video: false });
    })
    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
        cx.emit(PageEvent::OpenSource(Box::new(open.clone())));
    }))
    .on_menu(cx.listener(move |_, event: &ClickEvent, _, cx| {
        cx.emit(PageEvent::ContextMenu(Box::new(ContextMenu {
            kind: ContextMenuKind::OfficialRelease { playlist: menu.clone() },
            at: event.position(),
        })));
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_printed_in_different_colours_and_never_in_the_houses() {
        for house in 0..10 {
            for position in 0..18 {
                let world = world_of(position, house);
                assert_ne!(world, house);
                assert_ne!(world, world_of(position + 1, house), "{position} on {house}");
            }
        }
    }
}
