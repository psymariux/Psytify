//! The playlist dialog: the name of a new playlist, rename, delete confirmation, as those of the
//! Enter confirms, Esc, «Annulla» or a click on the scrim close it
//! (the scrim belongs to `Shell`, which shows the dialog above all). The same dialog asks to confirm before
//! removing a friend («Togliere NOME dagli amici?», the owner's decision: in the old client «Amici»
//! removed with one click); the core says the outcome with its social event.
//!
//! «Importa playlist» (from the Libreria) takes a pasted link of Spotify, YouTube, Deezer or SoundCloud and
//! sends `ExternalCmd::ImportLink`: the core saves the playlist, which opens when it appears; a link of
//! another service keeps the dialog open with the reason.
//!
//! The dialog sends the command to the core (`LibraryCmd::CreatePlaylist`, `RenamePlaylist`, `DeletePlaylist`)
//! and tells `Shell` what happened ([`DialogEvent`]): the notice to show (the core's library domain has no
//! events, and these are the same local texts), the playlist to open when
//! the core publishes it, the deleted one to remove from the history. The core cleans the name
//! (`config::clean_name`); here it is cleaned only for the notice.

use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, SharedString, Styled, Window, div,
};
use psytify_core::api::Track;
use psytify_core::collab::{CollabRole, InvitePreview};
use psytify_core::command::{CollabCmd, ExternalCmd, LibraryCmd, SocialCmd};
use psytify_core::config::{self, MAX_PLAYLISTS};
use psytify_core::import_link::{PlaylistLink, SUPPORTED, playlist_link, video_link};
use psytify_core::snapshot::CoverPhase;
use psytify_design::tokens::color::TEXT_ERROR;
use psytify_design::tokens::space::SPACE_3;
use psytify_design::tokens::type_::TYPE_META;
use uuid::Uuid;

use super::cover_dialog::Picked;
use crate::components::button::Button;
use crate::components::overlay::Dialog;
use crate::components::search_field::SearchField;
use crate::components::tile::Cover;
use crate::components::toggle::Toggle;
use crate::core_model::{Changed, CoreModel};
use crate::notices::Notice;
use crate::theme::{IdText, TypeStyle, col, dp};

/// Which dialog to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogRequest {
    /// A new playlist: empty (from the Libreria, and then it opens) or with tracks (from the menu of a
    /// track, and then you stay where you are).
    NewPlaylist {
        seed: Vec<Track>,
    },
    Rename {
        id: Uuid,
        name: String,
    },
    Delete {
        id: Uuid,
        name: String,
    },
    /// Removing a friend: their username and the name shown.
    Unfriend {
        handle: String,
        name: String,
    },
    /// A playlist from a streaming service link.
    ImportLink,
    /// The image the person picked for a playlist: the preview, then «Conferma» sends it (D-026).
    PlaylistCover {
        id: Uuid,
        name: String,
        picked: Picked,
    },
    /// Taking the playlist's own image away.
    RemoveCover {
        id: Uuid,
        name: String,
    },
    /// Collaborative invite link and contributors management.
    Collab {
        id: Uuid,
        name: String,
    },
    /// «Unirti a «titolo» di @owner?» after an invite link was looked up. «Accetta» is the only way in:
    /// no link joins a playlist by itself.
    JoinCollab {
        preview: InvitePreview,
    },
}

/// How the dialog ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogEvent {
    /// Closed without doing anything.
    Cancelled,
    Done {
        notice: Option<Notice>,
        /// The playlist just created: it opens when the core publishes it.
        open: Option<Uuid>,
        /// The playlist just deleted: the page and the history let it go.
        deleted: Option<Uuid>,
    },
}

/// What the dialog of a new playlist says, according to the tracks it starts with.
fn new_playlist_hint(seed: usize) -> String {
    match seed {
        0 => "Dai un nome alla playlist. Potrai aggiungere i brani dal menu «Altro» di un brano.".to_owned(),
        1 => "La playlist parte con il brano che hai scelto.".to_owned(),
        n => format!("La playlist parte con questi {n} brani."),
    }
}

/// The title of the confirmation for removing a friend.
fn unfriend_title(name: &str) -> String {
    format!("Togliere {name} dagli amici?")
}

/// The command that removes the friend, after the confirmation.
fn unfriend(handle: &str) -> SocialCmd {
    SocialCmd::FriendAction { handle: handle.to_owned(), add: false }
}

/// What the import dialog says under its title.
pub fn import_hint() -> String {
    format!(
        "Incolla il link di una playlist di {SUPPORTED}. I brani trovati nel catalogo entrano in una nuova \
         playlist; Apple Music, Tidal e Amazon Music non sono ancora supportati. Il link di un video di YouTube \
         lo riproduce."
    )
}

/// Why a pasted text cannot be imported, if it cannot.
pub fn import_refusal(text: &str) -> Option<String> {
    if video_link(text).is_some() {
        return None;
    }
    match playlist_link(text) {
        PlaylistLink::Supported(_) => None,
        PlaylistLink::Unsupported(service) => Some(format!("{service} non è ancora supportato.")),
        PlaylistLink::Other if text.trim().is_empty() => Some("Incolla prima il link.".to_owned()),
        PlaylistLink::Other => Some("Questo non è il link di una playlist che so leggere.".to_owned()),
    }
}

/// The notice when a playlist's image has been sent.
pub const COVER_SAVED: &str = "Immagine della playlist aggiornata";
/// The notice when a playlist's image has been taken away.
pub const COVER_REMOVED: &str = "Immagine della playlist rimossa";

/// Where the change of a playlist's image stands, read from the core.
#[derive(Clone, Debug, PartialEq)]
enum CoverStep {
    /// Nothing sent yet.
    Waiting,
    /// The server has the bytes (or is removing the image).
    Working,
    /// It did not work: the reason, in Italian.
    Failed(SharedString),
}

/// The notice while the server reads a pasted playlist.
pub const READING_LINK: &str = "Leggo la playlist e cerco i brani nel catalogo…";

/// The proposed name for a new playlist.
pub fn suggested_name(playlists: usize) -> String {
    format!("La mia playlist n. {}", playlists + 1)
}

pub struct PlaylistDialog {
    core: Entity<CoreModel>,
    request: DialogRequest,
    /// The name field (new playlist and rename), or the link (import).
    field: Option<Entity<SearchField>>,
    /// Why the pasted link was refused (import).
    error: Option<SharedString>,
    /// The change of a playlist's image: where it stands, and the image the playlist had when the dialog
    /// opened (a change of it, or the core's «done», closes the dialog).
    cover: CoverStep,
    cover_before: Option<psytify_core::playlist_cover::PlaylistCover>,
    /// The core has shown the change in progress.
    saw_busy: bool,
    focus: FocusHandle,
    _changes: Option<gpui::Subscription>,
}

impl EventEmitter<DialogEvent> for PlaylistDialog {}

impl PlaylistDialog {
    pub fn new(
        core: Entity<CoreModel>,
        request: DialogRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial = match &request {
            DialogRequest::NewPlaylist { .. } => {
                Some(suggested_name(core.read(cx).snapshot().library.playlists.len()))
            }
            DialogRequest::Rename { name, .. } => Some(name.clone()),
            DialogRequest::ImportLink => Some(String::new()),
            DialogRequest::Delete { .. }
            | DialogRequest::Unfriend { .. }
            | DialogRequest::PlaylistCover { .. }
            | DialogRequest::RemoveCover { .. }
            | DialogRequest::Collab { .. }
            | DialogRequest::JoinCollab { .. } => None,
        };
        let placeholder = match &request {
            DialogRequest::ImportLink => "https://open.spotify.com/playlist/…",
            _ => "Nome della playlist",
        };
        let this = cx.entity().downgrade();
        let field = initial.map(|text| {
            let submit = this.clone();
            let escape = this.clone();
            let change = this.clone();
            cx.new(|cx| {
                SearchField::new("playlist-name", placeholder, cx)
                    .plain()
                    .with_text(text)
                    .select_all_text()
                    .on_change(move |_, _, cx| {
                        change
                            .update(cx, |dialog, cx| {
                                if dialog.error.take().is_some() {
                                    cx.notify();
                                }
                            })
                            .ok();
                    })
                    .on_submit(move |text, _, cx| {
                        // The field is being updated: the text comes from it, it is not read back.
                        let text = text.to_owned();
                        submit.update(cx, |dialog, cx| dialog.confirm(Some(text), cx)).ok();
                    })
                    .on_escape(move |_, cx| {
                        escape.update(cx, |dialog, cx| dialog.cancel(cx)).ok();
                    })
            })
        });
        let focus = cx.focus_handle();
        match &field {
            Some(field) => {
                let handle = field.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            }
            None => window.focus(&focus, cx),
        }
        let cover_id = match &request {
            DialogRequest::PlaylistCover { id, .. } | DialogRequest::RemoveCover { id, .. } => Some(*id),
            _ => None,
        };
        let cover_before = cover_id.and_then(|id| {
            core.read(cx)
                .snapshot()
                .library
                .playlists
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| p.cover.clone())
        });
        let watch_collab = matches!(&request, DialogRequest::Collab { .. });
        // Only the image & collab dialogs wait for the core: the others answer at once.
        let changes = if let Some(id) = cover_id {
            Some(cx.subscribe(&core, move |this, core, changed: &Changed, cx| {
                if changed.social || changed.library {
                    this.cover_moved(id, &core, cx);
                }
            }))
        } else if watch_collab {
            Some(cx.subscribe(&core, move |_this, _, changed: &Changed, cx| {
                if changed.collab || changed.library {
                    cx.notify();
                }
            }))
        } else {
            None
        };
        Self {
            core,
            request,
            field,
            error: None,
            cover: CoverStep::Waiting,
            cover_before,
            saw_busy: false,
            focus,
            _changes: changes,
        }
    }

    /// The core published something while an image change was waiting: the server's answer, or the library
    /// holding the new image, ends it; the server's refusal stays on the dialog with its reason.
    fn cover_moved(&mut self, id: Uuid, core: &Entity<CoreModel>, cx: &mut Context<Self>) {
        if self.cover == CoverStep::Waiting {
            return;
        }
        let snapshot = core.read(cx).snapshot();
        let social = core.read(cx).social_view();
        let now = snapshot.library.playlists.iter().find(|p| p.id == id).and_then(|p| p.cover.clone());
        let notice = match self.request {
            DialogRequest::RemoveCover { .. } => COVER_REMOVED,
            _ => COVER_SAVED,
        };
        let done = DialogEvent::Done { notice: Some(Notice::info(notice)), open: None, deleted: None };
        match social.cover.as_ref().filter(|work| work.playlist == id).map(|work| &work.phase) {
            Some(CoverPhase::Uploading | CoverPhase::Removing) => self.saw_busy = true,
            Some(CoverPhase::Failed(error)) => {
                self.cover = CoverStep::Failed(error.to_string().into());
                cx.notify();
            }
            // Idle again after being busy, or the playlist now has another image: it is done. (Idle alone
            // proves nothing: a snapshot can come before the core has taken the command.)
            None if self.saw_busy || now != self.cover_before => cx.emit(done),
            None => {}
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        // An image on its way cannot be called back: the dialog waits for the answer.
        if self.cover == CoverStep::Working {
            return;
        }
        // «Annulla» on an invite question: nothing was joined, the preview goes away.
        if matches!(self.request, DialogRequest::JoinCollab { .. }) {
            self.core.read(cx).collab(CollabCmd::DismissInvite);
        }
        if matches!(self.cover, CoverStep::Failed(_)) {
            self.core.read(cx).social(SocialCmd::DismissCoverError);
        }
        cx.emit(DialogEvent::Cancelled);
    }

    /// Enter or the main button: the command to the core and the outcome to `Shell`.
    /// `typed` is the text when the field itself sends it (Enter); from the button it is read from the field.
    fn confirm(&mut self, typed: Option<String>, cx: &mut Context<Self>) {
        let typed = typed
            .or_else(|| self.field.as_ref().map(|field| field.read(cx).text().to_owned()))
            .unwrap_or_default();
        let snapshot = self.core.read(cx).snapshot();
        let event = match &self.request {
            DialogRequest::NewPlaylist { seed } => {
                if snapshot.library.playlists.len() >= MAX_PLAYLISTS {
                    DialogEvent::Done {
                        notice: Some(Notice::error(format!("Al massimo {MAX_PLAYLISTS} playlist"))),
                        open: None,
                        deleted: None,
                    }
                } else {
                    let id = Uuid::new_v4();
                    let name = config::clean_name(&typed);
                    let notice = Notice::info(format!("Playlist «{name}» creata"));
                    let open = seed.is_empty().then_some(id);
                    self.core.read(cx).library(LibraryCmd::CreatePlaylist {
                        id,
                        name,
                        tracks: seed.clone(),
                        pending: Vec::new(),
                    });
                    DialogEvent::Done { notice: Some(notice), open, deleted: None }
                }
            }
            DialogRequest::Rename { id, .. } => {
                self.core.read(cx).library(LibraryCmd::RenamePlaylist { id: *id, name: typed });
                DialogEvent::Done { notice: None, open: None, deleted: None }
            }
            DialogRequest::Delete { id, name } => {
                self.core.read(cx).library(LibraryCmd::DeletePlaylist(*id));
                DialogEvent::Done {
                    notice: Some(Notice::info(format!("Playlist «{name}» eliminata"))),
                    open: None,
                    deleted: Some(*id),
                }
            }
            DialogRequest::Unfriend { handle, .. } => {
                self.core.read(cx).social(unfriend(handle));
                DialogEvent::Done { notice: None, open: None, deleted: None }
            }
            DialogRequest::PlaylistCover { id, picked, .. } => {
                // Sending again after a refusal: the old error goes first.
                if self.cover == CoverStep::Working {
                    return;
                }
                let core = self.core.read(cx);
                core.social(SocialCmd::DismissCoverError);
                core.social(SocialCmd::SetPlaylistCover { id: *id, image: picked.image.clone() });
                self.cover = CoverStep::Working;
                self.saw_busy = false;
                cx.notify();
                return;
            }
            DialogRequest::RemoveCover { id, .. } => {
                if self.cover == CoverStep::Working {
                    return;
                }
                let core = self.core.read(cx);
                core.social(SocialCmd::DismissCoverError);
                core.social(SocialCmd::RemovePlaylistCover(*id));
                self.cover = CoverStep::Working;
                self.saw_busy = false;
                cx.notify();
                return;
            }
            DialogRequest::Collab { id, .. } => {
                let snapshot = self.core.read(cx).snapshot();
                if let Some(url) = snapshot.collab.playlists.get(id).and_then(|c| c.invite_url.clone()) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
                    DialogEvent::Done {
                        notice: Some(Notice::info("Link invito collaborativo copiato")),
                        open: None,
                        deleted: None,
                    }
                } else {
                    self.core.read(cx).collab(CollabCmd::CreateInvite { id: *id });
                    return;
                }
            }
            DialogRequest::JoinCollab { preview } => {
                // The only place that joins: the person pressed «Accetta» (or Enter on it).
                self.core.read(cx).collab(CollabCmd::AcceptInvite { code: preview.code.clone() });
                DialogEvent::Done {
                    notice: Some(Notice::info("Mi unisco alla playlist…")),
                    open: None,
                    deleted: None,
                }
            }
            DialogRequest::ImportLink => {
                if let Some(refusal) = import_refusal(&typed) {
                    self.error = Some(refusal.into());
                    cx.notify();
                    return;
                }
                // A video link (without a playlist) is played, not imported as a playlist.
                if video_link(&typed).is_some() && playlist_link(&typed) == PlaylistLink::Other {
                    let url = typed.trim().to_owned();
                    self.core.read(cx).external(ExternalCmd::PlayVideoLink { url });
                    cx.emit(DialogEvent::Done {
                        notice: Some(Notice::info("Apro il video…")),
                        open: None,
                        deleted: None,
                    });
                    return;
                }
                if snapshot.library.playlists.len() >= MAX_PLAYLISTS {
                    DialogEvent::Done {
                        notice: Some(Notice::error(format!("Al massimo {MAX_PLAYLISTS} playlist"))),
                        open: None,
                        deleted: None,
                    }
                } else {
                    let id = Uuid::new_v4();
                    let url = typed.trim().to_owned();
                    self.core.read(cx).external(ExternalCmd::ImportLink { url, save_as: Some(id) });
                    DialogEvent::Done {
                        notice: Some(Notice::info(READING_LINK)),
                        open: Some(id),
                        deleted: None,
                    }
                }
            }
        };
        cx.emit(event);
    }

    /// Esc and Enter when the dialog has no field (the confirmations).
    fn on_key(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => self.cancel(cx),
            "enter" => self.confirm(None, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Focusable for PlaylistDialog {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PlaylistDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cancel = Button::new("dialog-cancel", "Annulla")
            .secondary()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel(cx)));
        let ok = |label: &'static str| {
            Button::new("dialog-ok", label)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.confirm(None, cx)))
        };
        let dialog = match &self.request {
            DialogRequest::NewPlaylist { seed } => {
                Dialog::new("Nuova playlist", new_playlist_hint(seed.len()))
                    .button(cancel)
                    .button(ok("Crea").primary())
            }
            DialogRequest::Rename { .. } => {
                Dialog::new("Rinomina la playlist", "Il nuovo nome della playlist.")
                    .button(cancel)
                    .button(ok("Salva").primary())
            }
            DialogRequest::Delete { name, .. } => Dialog::new(
                "Eliminare la playlist?",
                SharedString::from(format!("«{name}» sparirà dalla libreria. I brani restano nel catalogo.")),
            )
            .button(cancel)
            .button(ok("Elimina").destructive()),
            DialogRequest::Unfriend { handle, name } => Dialog::new(
                unfriend_title(name),
                SharedString::from(format!(
                    "Non vedrete più cosa ascolta l'altro. Potrai mandare di nuovo una richiesta a @{handle}."
                )),
            )
            .button(cancel)
            .button(ok("Togli").destructive()),
            DialogRequest::JoinCollab { preview } => {
                Dialog::new(SharedString::from(preview.question()), SharedString::from(preview.detail()))
                    .button(cancel)
                    .button(ok("Accetta").primary())
            }
            DialogRequest::ImportLink => Dialog::new("Importa una playlist", import_hint())
                .button(cancel)
                .button(ok("Importa").primary()),
            DialogRequest::PlaylistCover { name, picked, .. } => {
                let working = self.cover == CoverStep::Working;
                let retry = matches!(self.cover, CoverStep::Failed(_));
                let confirm = ok(if retry { "Riprova" } else { "Conferma" }).primary().loading(working);
                let dialog = Dialog::new(
                    "Immagine della playlist",
                    SharedString::from(format!(
                        "Così apparirà «{name}». Puoi cambiarla o toglierla quando vuoi."
                    )),
                )
                .content(cover_preview(picked, &self.cover));
                // While the image is on its way the dialog has one inert button and no way out.
                if working { dialog.button(confirm) } else { dialog.button(cancel).button(confirm) }
            }
            DialogRequest::RemoveCover { name, .. } => {
                let working = self.cover == CoverStep::Working;
                let dialog = Dialog::new(
                    "Togliere l'immagine?",
                    SharedString::from(format!(
                        "«{name}» tornerà a usare le copertine dei suoi brani. Potrai scegliere un'altra immagine in qualsiasi momento."
                    )),
                );
                let dialog = match &self.cover {
                    CoverStep::Failed(reason) => dialog.content(cover_error(reason)),
                    _ => dialog,
                };
                let confirm = ok("Rimuovi").destructive().loading(working);
                if working { dialog.button(confirm) } else { dialog.button(cancel).button(confirm) }
            }
            DialogRequest::Collab { id, name } => {
                let snapshot = self.core.read(cx).snapshot();
                let info = snapshot.collab.playlists.get(id).cloned();
                let busy = snapshot.collab.busy.contains(id);
                let id_copy = *id;
                let core = self.core.clone();
                let scheme = crate::theme::md::scheme();
                let mut body = div().flex().flex_col().gap(dp(SPACE_3));
                if let Some(info) = &info {
                    if let Some(url) = &info.invite_url {
                        let url_copy = url.clone();
                        body = body.child(
                            div()
                                .p(dp(SPACE_3))
                                .rounded(crate::theme::r(psytify_design::identity::shape::SOFT))
                                .bg(crate::theme::md::c(scheme.surface_container_high))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(dp(SPACE_3))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .id_type(psytify_design::identity::typography::METADATA)
                                        .text_color(crate::theme::md::c(scheme.on_surface))
                                        .truncate()
                                        .child(SharedString::from(url_copy)),
                                )
                                .child(
                                    Button::new("collab-refresh", "Sincronizza")
                                        .secondary()
                                        .loading(busy)
                                        .on_click(move |_, _, cx| {
                                            core.read(cx).collab(CollabCmd::Refresh(id_copy));
                                        }),
                                ),
                        );
                    }
                    if !info.contributors.is_empty() {
                        let mut list = div().flex().flex_col().gap(dp(6.0));
                        let is_owner = info.role == CollabRole::Owner;
                        for member in &info.contributors {
                            let handle = member.handle.clone();
                            let role_label = if member.role == CollabRole::Owner {
                                "Proprietario"
                            } else {
                                "Collaboratore"
                            };
                            let revoke_core = self.core.clone();
                            let revoke_handle = handle.clone();
                            let mut row =
                                div().flex().items_center().justify_between().gap(dp(SPACE_3)).child(
                                    div()
                                        .id_type(psytify_design::identity::typography::SECONDARY_BODY)
                                        .text_color(crate::theme::md::c(scheme.on_surface))
                                        .child(SharedString::from(format!(
                                            "{} (@{}) · {role_label}",
                                            member.display_name, member.handle
                                        ))),
                                );
                            if is_owner && member.role == CollabRole::Collaborator {
                                row = row.child(
                                    Button::new(
                                        SharedString::from(format!("collab-revoke-{handle}")),
                                        "Rimuovi",
                                    )
                                    .destructive()
                                    .on_click(move |_, _, cx| {
                                        revoke_core.read(cx).collab(CollabCmd::RevokeCollaborator {
                                            id: id_copy,
                                            handle: revoke_handle.clone(),
                                        });
                                    }),
                                );
                            }
                            list = list.child(row);
                        }
                        body = body.child(list);
                    }
                } else {
                    body = body.child(
                        div()
                            .type_role(TYPE_META)
                            .text_color(crate::theme::md::c(scheme.on_surface_variant))
                            .child("Genera un link invito per condividere questa playlist e permettere ad altri di aggiungere o rimuovere brani."),
                    );
                }
                // «Rendi pubblica»: the playlist is listed on the owner's profile, and anyone can open it there. A
                // playlist not yet on the share site is put there by the first switch; a joined one is not ours.
                if info.as_ref().is_none_or(|i| i.role == CollabRole::Owner) {
                    let public = info.as_ref().is_some_and(|i| i.public);
                    let public_core = self.core.clone();
                    body = body.child(
                        Toggle::new("collab-public", public)
                            .label("Rendi pubblica")
                            .description(
                                "Compare tra le playlist pubbliche del tuo profilo e chiunque può aprirla.",
                            )
                            .disabled(busy)
                            .on_click(move |_, _, cx| {
                                public_core
                                    .read(cx)
                                    .collab(CollabCmd::SetPublic { id: id_copy, public: !public });
                            }),
                    );
                }
                let primary_label = if info.as_ref().and_then(|i| i.invite_url.as_ref()).is_some() {
                    "Copia link invito"
                } else {
                    "Genera link invito"
                };
                let mut dialog = Dialog::new(
                    SharedString::from(format!("Collaboratori · {name}")),
                    "Chi accetta l'invito può aggiungere e rimuovere brani in sincronia.",
                )
                .content(body)
                .button(cancel);
                if info.as_ref().is_some_and(|i| i.role == CollabRole::Owner) {
                    let rotate_core = self.core.clone();
                    dialog = dialog.button(
                        Button::new("collab-rotate", "Nuovo link").secondary().loading(busy).on_click(
                            move |_, _, cx| {
                                rotate_core.read(cx).collab(CollabCmd::RotateInvite { id: id_copy });
                            },
                        ),
                    );
                }
                dialog.button(ok(primary_label).primary().loading(busy))
            }
        };
        let dialog = match (&self.field, &self.error) {
            (Some(field), Some(error)) => dialog.content(
                div()
                    .flex()
                    .flex_col()
                    .gap(dp(SPACE_3))
                    .child(field.clone())
                    .child(div().type_role(TYPE_META).text_color(col(TEXT_ERROR)).child(error.clone())),
            ),
            (Some(field), None) => dialog.content(field.clone()),
            (None, _) => dialog,
        };
        div()
            .id("playlist-dialog")
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            // A click on the dialog does not reach the scrim behind it (which closes).
            .occlude()
            .child(dialog)
    }
}

/// The side of the preview: the playlist page's art is 248 dp; this is the same shape, smaller.
const PREVIEW_SIDE: f32 = 184.0;

/// The error line of a refused image, in the quiet style of the other dialogs.
fn cover_error(reason: &SharedString) -> gpui::Div {
    div().type_role(TYPE_META).text_color(col(TEXT_ERROR)).child(reason.clone())
}

/// What the person is about to confirm: the image in the playlist art's shape (centre-cropped square, as
/// the page draws it), its format and weight in the mono line, and where the send stands.
fn cover_preview(picked: &Picked, step: &CoverStep) -> gpui::Div {
    let scheme = crate::theme::md::scheme();
    let art = match &picked.preview {
        Some(image) => {
            Cover::new(PREVIEW_SIDE).radius(psytify_design::identity::shape::HERO).image(image.clone())
        }
        None => Cover::new(PREVIEW_SIDE).radius(psytify_design::identity::shape::HERO),
    };
    let facts = div()
        .id_type(psytify_design::identity::typography::METADATA)
        .text_color(crate::theme::md::c(scheme.on_surface_variant))
        .child(picked.facts());
    let mut column = div().flex().flex_col().items_center().gap(dp(SPACE_3)).child(art).child(facts);
    if picked.preview.is_none() {
        column = column.child(
            div()
                .type_role(TYPE_META)
                .text_color(crate::theme::md::c(scheme.on_surface_variant))
                .child("Anteprima non disponibile per questo formato: il server lo converte."),
        );
    }
    match step {
        CoverStep::Waiting => {}
        CoverStep::Working => {
            column = column.child(
                div()
                    .type_role(TYPE_META)
                    .text_color(crate::theme::md::c(scheme.on_surface_variant))
                    .child("Carico l'immagine…"),
            );
        }
        CoverStep::Failed(reason) => column = column.child(cover_error(reason)),
    }
    column
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_playlist_is_offered_the_next_number() {
        assert_eq!(suggested_name(0), "La mia playlist n. 1");
        assert_eq!(suggested_name(4), "La mia playlist n. 5");
    }

    #[test]
    fn the_hint_says_what_the_new_playlist_starts_with() {
        assert!(new_playlist_hint(0).starts_with("Dai un nome"));
        assert_eq!(new_playlist_hint(1), "La playlist parte con il brano che hai scelto.");
        assert_eq!(new_playlist_hint(3), "La playlist parte con questi 3 brani.");
    }

    #[test]
    fn the_import_dialog_refuses_what_it_cannot_read() {
        assert_eq!(import_refusal("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"), None);
        assert_eq!(
            import_refusal("https://music.apple.com/it/playlist/x/pl.u-1").as_deref(),
            Some("Apple Music non è ancora supportato.")
        );
        assert_eq!(import_refusal("https://youtu.be/oWfGOVWrueo"), None);
        assert!(import_refusal("https://www.youtube.com/watch?v=short").is_some());
        assert_eq!(import_refusal("  ").as_deref(), Some("Incolla prima il link."));
        assert!(import_refusal("https://example.org/x").is_some());
        assert!(import_hint().contains("Spotify, YouTube, YouTube Music, Deezer e SoundCloud"));
    }

    #[test]
    fn unfriending_asks_first_and_then_removes_the_friend() {
        assert_eq!(unfriend_title("Luca Bianchi"), "Togliere Luca Bianchi dagli amici?");
        assert!(matches!(
            unfriend("luca"),
            SocialCmd::FriendAction { handle, add: false } if handle == "luca"
        ));
    }
}
