//! The tray on Linux: a StatusNotifierItem (KDE, most panels; GNOME only with the AppIndicator extension) through
//! `ksni` on the same zbus 5 GPUI already brings. Registration and updates are futures on GPUI's background
//! executor; the D-Bus side runs on ksni's own executor thread, asleep until a call arrives. No watcher or no
//! host: no [`TrayEvent::Available`]`(true)`, and closing the window quits.

use ksni::menu::{MenuItem, StandardItem};
use ksni::{Icon, OfflineReason, ToolTip, TrayMethods};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{Menu, TrayEvent};

/// The sizes offered to the host, which picks the closest.
const SIDES: [u32; 4] = [16, 22, 32, 48];

struct Item {
    menu: Menu,
    events: UnboundedSender<TrayEvent>,
    icons: Vec<Icon>,
}

impl Item {
    fn send(&self, event: TrayEvent) {
        // A closed channel means the app is quitting.
        let _ = self.events.send(event);
    }
}

/// An underscore in a label marks the access key in DBusMenu: a track title shows it as written.
fn label(text: &str) -> String {
    text.replace('_', "__")
}

fn entry(text: &str, event: TrayEvent) -> MenuItem<Item> {
    StandardItem {
        label: label(text),
        activate: Box::new(move |item: &mut Item| item.send(event)),
        ..StandardItem::default()
    }
    .into()
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "psytify".to_owned()
    }

    fn title(&self) -> String {
        "Psytify".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: self.menu.tooltip(), ..ToolTip::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayEvent::Show);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem { label: label(self.menu.track_label()), enabled: false, ..StandardItem::default() }
                .into(),
            entry(self.menu.play_label(), TrayEvent::PlayPause),
            entry("Successivo", TrayEvent::Next),
            entry("Precedente", TrayEvent::Previous),
            MenuItem::Separator,
            entry(self.menu.window_label(), self.menu.window_event()),
            entry("Esci", TrayEvent::Quit),
        ]
    }

    fn watcher_online(&self) {
        self.send(TrayEvent::Available(true));
    }

    fn watcher_offline(&self, _reason: OfflineReason) -> bool {
        // The panel restarted or went away: the window must not stay hidden with no way back. The service
        // keeps waiting for a new watcher.
        self.send(TrayEvent::Available(false));
        true
    }
}

/// ARGB32 in network order, as the specification wants.
fn icons() -> Vec<Icon> {
    SIDES
        .iter()
        .filter_map(|side| super::icon(*side))
        .map(|pixels| Icon {
            width: pixels.width as i32,
            height: pixels.height as i32,
            data: pixels.rgba.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [a, r, g, b]).collect(),
        })
        .collect()
}

pub struct Backend {
    /// The menus to show; dropping it ends the update loop and the service.
    menus: UnboundedSender<Menu>,
}

impl Backend {
    pub fn start(menu: Menu, events: UnboundedSender<TrayEvent>, cx: &gpui::App) -> Self {
        let (menus, mut next) = unbounded_channel::<Menu>();
        let item = Item { menu, events: events.clone(), icons: icons() };
        cx.background_executor()
            .spawn(async move {
                let handle = match item.spawn().await {
                    Ok(handle) => handle,
                    Err(error) => {
                        eprintln!("psytify: icona nella barra di sistema non disponibile: {error}");
                        return;
                    }
                };
                let _ = events.send(TrayEvent::Available(true));
                while let Some(menu) = next.recv().await {
                    if handle.update(|item| item.menu = menu).await.is_none() {
                        return;
                    }
                }
                handle.shutdown().await;
            })
            .detach();
        Self { menus }
    }

    pub fn set(&self, menu: Menu) {
        let _ = self.menus.send(menu);
    }

    /// The host drops the item when our D-Bus connection closes with the process: nothing to do now.
    pub fn shutdown(&self) {}
}
