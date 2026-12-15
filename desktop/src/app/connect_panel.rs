//! The Connect right-side panel (`image_9.png`): Quiet intensity, tokens only.
//!
//! Shows "Connect" + close header, the highlighted "Questo computer" card, an optional
//! "In riproduzione su <device>" indicator when controlling a remote peer, the discovered LAN
//! devices list, empty state ("Nessun altro dispositivo trovato" + 3 help rows), and the
//! signed-out one-time 6-digit PIN pairing UI.

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use psytify_core::command::ConnectCmd;
use psytify_core::snapshot::{ConnectDevice, ConnectView, DeviceKind};
use psytify_design::identity;
use uuid::Uuid;

use crate::components::button::{Button, ButtonKind};
use crate::components::icon_button::IconButton;
use crate::components::search_field::SearchField;
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::md::icons::{self, Glyph, Icon};
use crate::theme::{IdText, dp, md, r};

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

impl Render for ConnectPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = md::scheme();
        let view = Arc::clone(&self.view);
        let local_active = view.target.is_none();

        let header = div()
            .flex_none()
            .h(dp(56.0))
            .px(dp(identity::space::S4))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .id_type(identity::typography::SECTION_TITLE)
                    .text_color(md::c(scheme.on_surface))
                    .child("Connect"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(identity::space::S1))
                    .child({
                        let core = self.core.clone();
                        IconButton::new("connect-refresh", "icon_restart")
                            .size(32.0)
                            .glyph_size(18.0)
                            .tooltip("Cerca dispositivi", None)
                            .on_click(move |_, _, cx| core.read(cx).connect(ConnectCmd::Refresh))
                    })
                    .child(
                        IconButton::new("connect-close", "icon_close")
                            .size(32.0)
                            .glyph_size(18.0)
                            .tooltip("Chiudi", None)
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ConnectEvent::Close))),
                    ),
            );

        // Highlighted "Questo computer" card (as in image_9.png):
        // Active locally -> accented border + primary title; controlling remote -> clickable to return playback here.
        let this_card = {
            let core = self.core.clone();
            let card_bg = if local_active { scheme.surface_container_high } else { scheme.surface_container };
            let card_border = if local_active { scheme.primary } else { scheme.outline_variant };
            let icon_color = if local_active { scheme.primary } else { scheme.on_surface };
            let title_color = if local_active { scheme.primary } else { scheme.on_surface };
            let sub = if local_active {
                format!("{} · Dispositivo corrente", view.this_device.name)
            } else {
                format!("{} · Tocca per riprendere qui", view.this_device.name)
            };
            let mut card = div()
                .id("connect-this-device")
                .w_full()
                .p(dp(identity::space::S3))
                .rounded(r(identity::shape::TILE))
                .bg(md::c(card_bg))
                .border_1()
                .border_color(md::c(card_border))
                .flex()
                .items_center()
                .gap(dp(identity::space::S3))
                .child(Icon::new(icons::SPEAKER, md::c(icon_color)).size(22.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(dp(2.0))
                        .child(
                            div()
                                .id_type(identity::typography::TRACK_TITLE)
                                .text_color(md::c(title_color))
                                .truncate()
                                .child("Questo computer"),
                        )
                        .child(
                            div()
                                .id_type(identity::typography::SECONDARY_BODY)
                                .text_color(md::c(scheme.on_surface_variant))
                                .truncate()
                                .child(sub),
                        ),
                );
            if !local_active {
                card = with_tooltip(
                    card.cursor_pointer()
                        .hover(|s| s.bg(md::c(scheme.surface_container_highest)))
                        .on_click(move |_, _, cx| core.read(cx).connect(ConnectCmd::ReturnToThisDevice)),
                    "Trasferisci la riproduzione su questo computer",
                    None,
                );
            }
            card
        };

        // Active remote target card ("In riproduzione su <device>").
        let remote_banner = view.target.as_ref().map(|target| {
            let core_return = self.core.clone();
            let core_disconnect = self.core.clone();
            let subtitle = target
                .track
                .as_ref()
                .map(|t| format!("{} — {}", t.title, t.artist.name))
                .unwrap_or_else(|| "Connesso · Pronto per i comandi".into());
            div()
                .w_full()
                .p(dp(identity::space::S3))
                .rounded(r(identity::shape::TILE))
                .bg(md::c(scheme.surface_container_high))
                .border_1()
                .border_color(md::c(scheme.primary))
                .flex()
                .flex_col()
                .gap(dp(identity::space::S2))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(identity::space::S2))
                        .child(Icon::new(device_glyph(target.kind), md::c(scheme.primary)).size(18.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .id_type(identity::typography::TRACK_TITLE)
                                .text_color(md::c(scheme.primary))
                                .truncate()
                                .child(format!("In riproduzione su {}", target.name)),
                        ),
                )
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .truncate()
                        .child(subtitle),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(identity::space::S2))
                        .child(
                            Button::new("connect-return-here", "Riprendi qui")
                                .kind(ButtonKind::Secondary)
                                .on_click(move |_, _, cx| {
                                    core_return.read(cx).connect(ConnectCmd::ReturnToThisDevice);
                                }),
                        )
                        .child(
                            Button::new("connect-disconnect", "Disconnetti")
                                .kind(ButtonKind::Ghost)
                                .on_click(move |_, _, cx| {
                                    core_disconnect.read(cx).connect(ConnectCmd::Disconnect);
                                }),
                        ),
                )
        });

        let controlled_note = view.controlled_by.as_ref().map(|controller| {
            div()
                .w_full()
                .px(dp(identity::space::S3))
                .py(dp(identity::space::S2))
                .rounded(r(identity::shape::SOFT))
                .bg(md::c(scheme.surface_container_low))
                .border_1()
                .border_color(md::c(scheme.outline_variant))
                .id_type(identity::typography::METADATA)
                .text_color(md::c(scheme.on_surface_variant))
                .child(format!("Controllato da {controller}"))
        });

        // Signed-out pairing PIN card (displayed when no account is signed in).
        let local_pin_card = view.this_device.pin.as_ref().map(|pin| {
            let core = self.core.clone();
            div()
                .w_full()
                .p(dp(identity::space::S3))
                .rounded(r(identity::shape::TILE))
                .bg(md::c(scheme.surface_container_low))
                .border_1()
                .border_color(md::c(scheme.outline_variant))
                .flex()
                .flex_col()
                .gap(dp(identity::space::S2))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id_type(identity::typography::METADATA)
                                .text_color(md::c(scheme.on_surface_variant))
                                .child("PIN di abbinamento (senza account)"),
                        )
                        .child(
                            Button::new("connect-regen-pin", "Rigenera")
                                .kind(ButtonKind::Ghost)
                                .on_click(move |_, _, cx| core.read(cx).connect(ConnectCmd::RegeneratePin)),
                        ),
                )
                .child(
                    div()
                        .id_type(identity::typography::NUMERIC)
                        .text_size(dp(24.0))
                        .font_weight(crate::theme::geist_weight(600))
                        .text_color(md::c(scheme.on_surface))
                        .child(format_pin(pin)),
                )
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Inserisci questo codice monouso sull'altro dispositivo per collegarlo su questa rete Wi-Fi."),
                )
        });

        // PIN entry dialog card when selecting a signed-out LAN peer.
        let pin_prompt_card = view.pin_prompt.as_ref().map(|prompt| {
            let device_id = prompt.device_id;
            let core_submit = self.core.clone();
            let core_cancel = self.core.clone();
            let pin_field = self.pin_field.clone();
            div()
                .w_full()
                .p(dp(identity::space::S3))
                .rounded(r(identity::shape::TILE))
                .bg(md::c(scheme.surface_container))
                .border_1()
                .border_color(md::c(scheme.outline))
                .flex()
                .flex_col()
                .gap(dp(identity::space::S2))
                .child(
                    div()
                        .id_type(identity::typography::TRACK_TITLE)
                        .text_color(md::c(scheme.on_surface))
                        .child(format!("Abbina {}", prompt.device_name)),
                )
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Inserisci il PIN a 6 cifre mostrato sull'altro dispositivo."),
                )
                .child(self.pin_field.clone())
                .children(prompt.error.as_ref().map(|err| {
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.error))
                        .child(err.clone())
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(dp(identity::space::S2))
                        .child(
                            Button::new("connect-pin-submit", "Connetti").kind(ButtonKind::Primary).on_click(
                                move |_, _, cx| {
                                    let pin = pin_field.read(cx).text().to_owned();
                                    core_submit
                                        .read(cx)
                                        .connect(ConnectCmd::SubmitPin { id: device_id, pin });
                                },
                            ),
                        )
                        .child(
                            Button::new("connect-pin-cancel", "Annulla").kind(ButtonKind::Ghost).on_click(
                                move |_, _, cx| core_cancel.read(cx).connect(ConnectCmd::CancelPin),
                            ),
                        ),
                )
        });

        let devices_section = if view.devices.is_empty() {
            div()
                .flex()
                .flex_col()
                .gap(dp(identity::space::S4))
                .pt(dp(identity::space::S2))
                .child(
                    div()
                        .id_type(identity::typography::TRACK_TITLE)
                        .text_color(md::c(scheme.on_surface))
                        .child("Nessun altro dispositivo trovato"),
                )
                .child(help_row(
                    icons::SENSORS,
                    "Controlla il Wi-Fi",
                    "Collega i dispositivi che usi alla stessa rete Wi-Fi.",
                ))
                .child(help_row(
                    icons::PLAY_CIRCLE,
                    "Riproduci da un altro dispositivo",
                    "Apparirà automaticamente qui.",
                ))
                .child(help_row(
                    icons::INFO,
                    "Apri l'app Psytify",
                    "L'app può rilevare gli altri dispositivi sulla rete locale.",
                ))
                .into_any_element()
        } else {
            let mut list =
                div().flex().flex_col().gap(dp(identity::space::S2)).pt(dp(identity::space::S2)).child(
                    div()
                        .id_type(identity::typography::METADATA)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child("Dispositivi sulla rete"),
                );
            for (ix, device) in view.devices.iter().enumerate() {
                list = list.child(device_row(ix, device, view.connecting_to == Some(device.id), &self.core));
            }
            list.into_any_element()
        };

        let body = div()
            .id("connect-panel-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(dp(identity::space::S4))
            .pb(dp(identity::space::S5))
            .flex()
            .flex_col()
            .gap(dp(identity::space::S3))
            .child(this_card)
            .children(remote_banner)
            .children(controlled_note)
            .children(pin_prompt_card)
            .child(devices_section)
            .children(local_pin_card);

        div()
            .id("connect-panel")
            .size_full()
            .flex()
            .flex_col()
            .bg(md::c(scheme.surface))
            .border_l(crate::theme::hairline(window))
            .border_color(md::c(scheme.outline_variant))
            .child(header)
            .child(body)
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
    device: &ConnectDevice,
    connecting: bool,
    core: &Entity<CoreModel>,
) -> gpui::Stateful<gpui::Div> {
    let scheme = md::scheme();
    let id = device.id;
    let core = core.clone();
    let status: SharedString = if device.connected {
        "Connesso".into()
    } else if connecting {
        "Connessione in corso…".into()
    } else if device.same_account && !device.requires_pin {
        "Stesso account · Pronto".into()
    } else {
        "Richiede PIN".into()
    };
    let bg = if device.connected { scheme.surface_container_high } else { scheme.surface_container_low };
    let fg = if device.connected { scheme.primary } else { scheme.on_surface };
    div()
        .id(("connect-device", ix))
        .w_full()
        .p(dp(identity::space::S3))
        .rounded(r(identity::shape::TILE))
        .bg(md::c(bg))
        .border_1()
        .border_color(md::c(if device.connected { scheme.primary } else { scheme.outline_variant }))
        .cursor_pointer()
        .hover(|s| s.bg(md::c(scheme.surface_container_high)))
        .on_click(move |_, _, cx| core.read(cx).connect(ConnectCmd::SelectDevice { id, pin: None }))
        .flex()
        .items_center()
        .gap(dp(identity::space::S3))
        .child(Icon::new(device_glyph(device.kind), md::c(fg)).size(20.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(dp(2.0))
                .child(
                    div()
                        .id_type(identity::typography::TRACK_TITLE)
                        .text_color(md::c(fg))
                        .truncate()
                        .child(device.name.clone()),
                )
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .truncate()
                        .child(status),
                ),
        )
        .when(device.connected, |row| row.child(Icon::new(icons::CHECK, md::c(scheme.primary)).size(16.0)))
}

fn help_row(glyph: Glyph, title: &'static str, body: &'static str) -> gpui::Div {
    let scheme = md::scheme();
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(dp(identity::space::S3))
        .child(
            div()
                .flex_none()
                .pt(dp(2.0))
                .child(Icon::new(glyph, md::c(scheme.on_surface_variant)).size(20.0)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(dp(2.0))
                .child(
                    div()
                        .id_type(identity::typography::BODY)
                        .text_color(md::c(scheme.on_surface))
                        .child(title),
                )
                .child(
                    div()
                        .id_type(identity::typography::SECONDARY_BODY)
                        .text_color(md::c(scheme.on_surface_variant))
                        .child(body),
                ),
        )
}
