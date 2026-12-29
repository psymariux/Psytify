//! The Connect side panel (Quiet): where the music plays, and where else it could.
//!
//! «Questo computer» first, chosen while it plays here; the remote device being controlled, with «Riprendi qui»; the
//! devices found on the network; with none, what to check. Signed out, a device is paired with a six-digit code,
//! printed large at the foot, and asked for in place when the listener picks another signed-out device.

use crate::components::press::Press as _;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use psytify_core::command::ConnectCmd;
use psytify_core::snapshot::{ConnectDevice, ConnectView, DeviceKind};
use psytify_design::identity::lacquer::{CARD_TITLE, PAGE, ROW, SECTION};
use psytify_design::identity::space::{S1, S2, S3, S4, S5};
use psytify_design::identity::typography::{BODY, SECONDARY_BODY, TRACK_TITLE};
use uuid::Uuid;

use crate::components::button::Button;
use crate::components::icon_button::IconButton;
use crate::components::search_field::SearchField;
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::md::icons::{self, Glyph, Icon};
use crate::theme::{DisplayText as _, IdText as _, dp, md};

pub enum ConnectEvent {
    Close,
}

impl EventEmitter<ConnectEvent> for ConnectPanel {}

pub struct ConnectPanel {
    core: Entity<CoreModel>,
    view: Arc<ConnectView>,
    pin_field: Entity<SearchField>,
    prompt_for: Option<Uuid>,
    _changes: Subscription,
}

fn pin_chars(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn format_pin(pin: &str) -> String {
    if pin.len() == 6 { format!("{} {}", &pin[..3], &pin[3..]) } else { pin.to_owned() }
}

impl ConnectPanel {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let view = core.read(cx).connect_view();
        let prompt_for = view.pin_prompt.as_ref().map(|p| p.device_id);
        let core_submit = core.clone();
        let panel_weak = cx.weak_entity();
        let pin_field = cx.new(|cx| {
            SearchField::new("connect-pin-input", "PIN a 6 cifre", cx)
                .plain()
                .large()
                .sanitize(pin_chars)
                .max_chars(6)
                .on_submit(move |text, _, cx| {
                    let pin = text.to_owned();
                    let core_submit = core_submit.clone();
                    let _ = panel_weak.update(cx, |this, cx| {
                        if let Some(prompt) = &this.view.pin_prompt {
                            core_submit
                                .read(cx)
                                .connect(ConnectCmd::SubmitPin { id: prompt.device_id, pin: pin.clone() });
                        }
                    });
                })
        });
        let changes = cx.subscribe(&core, |this, core, changed: &Changed, cx| {
            if changed.connect {
                this.refresh(&core, cx);
            }
        });
        Self { core, view, pin_field, prompt_for, _changes: changes }
    }

    fn refresh(&mut self, core: &Entity<CoreModel>, cx: &mut Context<Self>) {
        self.view = core.read(cx).connect_view();
        let next_prompt = self.view.pin_prompt.as_ref().map(|p| p.device_id);
        if next_prompt != self.prompt_for {
            self.prompt_for = next_prompt;
            self.pin_field.update(cx, |field, cx| field.reset(cx));
        }
        cx.notify();
    }
}

/// A stretch of the panel with a face of its own, on the slab.
fn plate(chosen: bool) -> gpui::Div {
    let fill = if chosen { md::planes().chosen } else { md::scheme().surface_container_high };
    div().w_full().p(dp(S3)).rounded(dp(ROW)).bg(md::c(fill)).flex().flex_col().gap(dp(S2))
}

/// The quiet line under a name.
fn line(text: impl Into<SharedString>) -> gpui::Div {
    div().id_type(SECONDARY_BODY).text_color(md::soft()).child(text.into())
}

/// A device: its glyph, its name and what it is doing.
fn device(glyph: Glyph, name: impl Into<SharedString>, status: impl Into<SharedString>) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(dp(S3))
        .child(Icon::new(glyph, md::on_surface()).size(24.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().id_type(TRACK_TITLE).text_color(md::on_surface()).truncate().child(name.into()))
                .child(line(status).truncate()),
        )
}

impl Render for ConnectPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = md::scheme();
        let view = Arc::clone(&self.view);
        let here = view.target.is_none();
        let send = |cmd: ConnectCmd| {
            let core = self.core.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| core.read(cx).connect(cmd.clone())
        };

        let header = div()
            .flex_none()
            .h(dp(60.0))
            .pl(dp(S5))
            .pr(dp(S3))
            .flex()
            .items_center()
            .justify_between()
            .child(div().display(SECTION).text_color(md::on_surface()).child("Connect"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(S1))
                    .child(
                        IconButton::new("connect-refresh", "icon_restart")
                            .size(36.0)
                            .tooltip("Cerca dispositivi", None)
                            .on_click(send(ConnectCmd::Refresh)),
                    )
                    .child(
                        IconButton::new("connect-close", "icon_close")
                            .size(36.0)
                            .tooltip("Chiudi", None)
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ConnectEvent::Close))),
                    ),
            );

        let status = if here {
            format!("{} · Suona qui", view.this_device.name)
        } else {
            format!("{} · Premi per riprendere qui", view.this_device.name)
        };
        let mut this_computer =
            plate(here).id("connect-this-device").child(device(icons::SPEAKER, "Questo computer", status));
        if !here {
            this_computer = with_tooltip(
                this_computer
                    .cursor_pointer()
                    .hover(|s| s.bg(md::c(scheme.surface_container_highest)))
                    .on_press(send(ConnectCmd::ReturnToThisDevice)),
                "Trasferisci la riproduzione su questo computer",
                None,
            );
        }

        // The device being controlled.
        let remote = view.target.as_ref().map(|target| {
            let track = target
                .track
                .as_ref()
                .map_or_else(|| "Pronto".to_owned(), |t| format!("{} · {}", t.title, t.artist.name));
            plate(true)
                .child(device(device_glyph(target.kind), format!("Suona su {}", target.name), track))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S2))
                        .child(
                            Button::new("connect-return-here", "Riprendi qui")
                                .primary()
                                .on_click(send(ConnectCmd::ReturnToThisDevice)),
                        )
                        .child(
                            Button::new("connect-disconnect", "Disconnetti")
                                .ghost()
                                .on_click(send(ConnectCmd::Disconnect)),
                        ),
                )
        });

        let controlled = view
            .controlled_by
            .as_ref()
            .map(|controller| plate(false).child(line(format!("Controllato da {controller}"))));

        // Signed out: the code another device asks for.
        let own_pin = view.this_device.pin.as_ref().map(|pin| {
            plate(false)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(line("Il codice di questo computer"))
                        .child(
                            Button::new("connect-regen-pin", "Cambia")
                                .ghost()
                                .on_click(send(ConnectCmd::RegeneratePin)),
                        ),
                )
                .child(div().display(PAGE).text_color(md::on_surface()).child(format_pin(pin)))
                .child(line("Scrivilo sull'altro dispositivo per collegarlo da questa rete Wi-Fi."))
        });

        // Signed out: the code of the device just picked.
        let ask_pin = view.pin_prompt.as_ref().map(|prompt| {
            let device_id = prompt.device_id;
            let core = self.core.clone();
            let pin_field = self.pin_field.clone();
            plate(true)
                .child(
                    div()
                        .id_type(TRACK_TITLE)
                        .text_color(md::on_surface())
                        .child(format!("Abbina {}", prompt.device_name)),
                )
                .child(line("Scrivi le 6 cifre che vedi sull'altro dispositivo."))
                .child(self.pin_field.clone())
                .children(prompt.error.as_ref().map(|err| {
                    div().id_type(SECONDARY_BODY).text_color(md::c(scheme.error)).child(err.clone())
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(S2))
                        .child(Button::new("connect-pin-submit", "Connetti").primary().on_click(
                            move |_, _, cx| {
                                let pin = pin_field.read(cx).text().to_owned();
                                core.read(cx).connect(ConnectCmd::SubmitPin { id: device_id, pin });
                            },
                        ))
                        .child(
                            Button::new("connect-pin-cancel", "Annulla")
                                .ghost()
                                .on_click(send(ConnectCmd::CancelPin)),
                        ),
                )
        });

        let heading = |text: &'static str| {
            div().pt(dp(S4)).pb(dp(S1)).display(CARD_TITLE).text_color(md::on_surface()).child(text)
        };
        let others = if view.devices.is_empty() {
            div()
                .flex()
                .flex_col()
                .gap(dp(S4))
                .child(heading("Nessun altro dispositivo"))
                .child(help_row(
                    icons::SENSORS,
                    "Controlla il Wi-Fi",
                    "I dispositivi devono stare sulla stessa rete.",
                ))
                .child(help_row(
                    icons::PLAY_CIRCLE,
                    "Apri Psytify sull'altro dispositivo",
                    "Appena lo trova, compare qui da solo.",
                ))
        } else {
            div().flex().flex_col().gap(dp(S2)).child(heading("Sulla tua rete")).children(
                view.devices.iter().enumerate().map(|(ix, device)| {
                    device_row(ix, device, view.connecting_to == Some(device.id), &self.core)
                }),
            )
        };

        div().id("connect-panel").size_full().flex().flex_col().child(header).child(
            div()
                .id("connect-panel-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(dp(S4))
                .pb(dp(S5))
                .flex()
                .flex_col()
                .gap(dp(S2))
                .child(this_computer)
                .children(remote)
                .children(controlled)
                .children(ask_pin)
                .child(others)
                .children(own_pin.map(|pin| div().pt(dp(S4)).child(pin))),
        )
    }
}

fn device_glyph(kind: DeviceKind) -> Glyph {
    match kind {
        DeviceKind::Desktop => icons::SPEAKER,
        DeviceKind::Mobile => icons::HEADPHONES,
    }
}

fn device_row(
    ix: usize,
    found: &ConnectDevice,
    connecting: bool,
    core: &Entity<CoreModel>,
) -> gpui::Stateful<gpui::Div> {
    let scheme = md::scheme();
    let id = found.id;
    let core = core.clone();
    let status = if found.connected {
        "Collegato"
    } else if connecting {
        "Mi collego…"
    } else if found.same_account && !found.requires_pin {
        "Stesso account, pronto"
    } else {
        "Chiede il codice"
    };
    let row = device(device_glyph(found.kind), found.name.clone(), status)
        .when(found.connected, |row| row.child(Icon::new(icons::CHECK, md::on_surface()).size(18.0)));
    plate(found.connected)
        .id(("connect-device", ix))
        .cursor_pointer()
        .hover(|s| s.bg(md::c(scheme.surface_container_highest)))
        .on_press(move |_, _, cx| core.read(cx).connect(ConnectCmd::SelectDevice { id, pin: None }))
        .child(row)
}

fn help_row(glyph: Glyph, title: &'static str, body: &'static str) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(dp(S3))
        .child(div().flex_none().pt(dp(2.0)).child(Icon::new(glyph, md::on_surface()).size(20.0)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().id_type(BODY).text_color(md::on_surface()).child(title))
                .child(line(body)),
        )
}
