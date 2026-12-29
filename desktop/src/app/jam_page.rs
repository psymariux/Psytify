//! «Jam» (`Page::Jam`): listening together, and the
//! art direction («Jam: the code large with a copy button, members as avatars in a row, live badge `LIVE` while
//! connected»; the code is Geist Mono at the page-title size since the Moonlit polish). A sidebar page between Scaricati and Amici.
//!
//! Without a jam: the friends' invitations (Entra, Ignora), then the «Ascolta insieme» card with the name to
//! show in the room, «Crea una jam» and joining with a code (six letters or digits, filtered and upper-cased
//! while typing; «Entra» lights up only with a valid code, `jam::valid_code`). If the jam closed on its own
//! the card says so in `TEXT_ERROR` under the buttons, with «Riprova». The core has no «reconnecting» state:
//! a lost link closes the jam (`JamEvent::Closed`) and the page comes back here.
//!
//! Connecting: the loader and «Connessione in corso…», with «Esci dalla jam». In the room: the code in Geist
//! Mono with the copy button and the `LIVE` badge, who is there as avatars in a row, then the people
//! (`PersonRow`, «Tu» marks you) and the friends to invite (Scegli / Scelto, «Invia l'invito»). Everything
//! sits at the frame margins and enters with the page-enter move.
//!
//! Rows and texts are a pure function of the jam and social views (`model`, `rows`), rebuilt when the core
//! publishes either; the page redraws only if the result changes. No timer: an idle jam wakes nothing.

use gpui::{
    AnyElement, AppContext, ClickEvent, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement,
    IntoElement, ListAlignment, ListState, ParentElement, Render, SharedString, Styled, Subscription,
    WeakEntity, Window, div, list, px,
};
use psytify_core::command::{JamCmd, SocialCmd};
use psytify_core::jam::{self, CODE_LEN, MAX_MEMBERS, MAX_NAME_CHARS};
use psytify_core::snapshot::{Account, JamEvent, JamPhase, JamView, SocialEvent, SocialView};
use psytify_design::identity::lacquer::{CARD_TITLE, GAP, POSTER};
use psytify_design::sprite;
use psytify_design::tokens::color::{TEXT_ERROR, TEXT_SECONDARY};
use psytify_design::tokens::size::cover::ART_ROW;
use psytify_design::tokens::space::{SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6};
use psytify_design::tokens::type_::{TYPE_BODY, TYPE_META};

use super::PageEvent;
use super::page_frame::PageFrame;
use super::people::{QuickMenu, attach_menu, copy_handle, line_chars, status};
use crate::components::badge::live_kicker;
use crate::components::button::Button;
use crate::components::card::Card;
use crate::components::frame::Frame;
use crate::components::indicators::LoadingIndicator;
use crate::components::menu::{MenuItem, MenuPanel};
use crate::components::person_row::{PersonRow, Status};
use crate::components::poster::{Cast, Poster};
use crate::components::search_field::SearchField;
use crate::components::section::{PageTitle, note_at, title_meta_at};
use crate::components::tile::Cover;
use crate::components::tooltip::with_tooltip;
use crate::core_model::{Changed, CoreModel};
use crate::notices::Notice;
use crate::theme::{DisplayText as _, TypeStyle, col, dp, md};

/// The code filter while typing: ASCII letters and digits, in upper case. The
/// field keeps at most [`CODE_LEN`] of them.
pub fn code_chars(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

/// Where one is with the jam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Idle,
    Connecting,
    Open,
}

/// A person in the room.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MemberLine {
    name: SharedString,
    you: bool,
}

/// A friend's invitation, with the texts ready.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InviteLine {
    code: String,
    handle: String,
    name: SharedString,
    line: SharedString,
}

/// A friend to invite.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FriendLine {
    handle: String,
    name: SharedString,
    avatar: Option<SharedString>,
    status: Status,
}

/// The friends to invite, as the page can show them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Invitable {
    /// Without sign-in or without a username.
    #[default]
    SignedOut,
    Loading,
    Ready(Vec<FriendLine>),
}

/// The error that closed the jam, if it has not already been left.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Failure {
    seq: u64,
    text: SharedString,
    /// «Riprova» makes sense: a wrong code is corrected, not retried.
    retry: bool,
}

/// Everything the page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Model {
    stage: Stage,
    /// The room's code (empty until the room says it).
    code: SharedString,
    members: Vec<MemberLine>,
    /// «3 di 8».
    count: SharedString,
    invites: Vec<InviteLine>,
    friends: Invitable,
    /// The invitations are being sent.
    inviting: bool,
    failure: Option<Failure>,
}

/// The phrases of a status row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    SignIn,
    Loading,
    NoFriends,
}

impl Line {
    fn text(self) -> &'static str {
        match self {
            Self::SignIn => "Accedi con un profilo per invitare i tuoi amici.",
            Self::Loading => "Carico i tuoi amici…",
            Self::NoFriends => "Non hai ancora amici da invitare: trovali dalla pagina Amici.",
        }
    }
}

/// A row of the list, in the order it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// «Inviti» and how many.
    InvitesHeading(usize),
    Invite(usize),
    /// The «Ascolta insieme» card: name, create, code, join.
    Start,
    /// The room card: code, `LIVE`, avatars (or the loader while connecting).
    Room,
    /// «Persone» and «N di 8».
    MembersHeading,
    Member(usize),
    /// «Invita amici» and how many have been chosen.
    InviteHeading,
    Friend(usize),
    Note(Line),
    /// «Invia l'invito».
    Send,
}

/// The people and the texts of the page, from the two views. Pure. `dismissed` is the last event of the jam already
/// left (by writing or starting again): an older error is no longer shown.
fn model(jam: &JamView, social: &SocialView, dismissed: u64) -> Model {
    let stage = match jam.phase {
        JamPhase::Idle => Stage::Idle,
        JamPhase::Connecting => Stage::Connecting,
        JamPhase::Open => Stage::Open,
    };
    let members: Vec<MemberLine> = jam
        .members
        .iter()
        .map(|member| MemberLine { name: member.name.clone().into(), you: jam.you == Some(member.id) })
        .collect();
    let count = format!("{} di {MAX_MEMBERS}", members.len()).into();
    let invites = social
        .jam_invites
        .iter()
        .map(|invite| InviteLine {
            code: invite.code.clone(),
            handle: invite.from_handle.clone(),
            name: invite.from_name.clone().into(),
            line: format!("@{} ti invita in una jam", invite.from_handle).into(),
        })
        .collect();
    // The friends to invite are needed only in the room: outside, their changing presence redraws nothing.
    let friends = match (&social.account, social.friends.ready()) {
        _ if stage != Stage::Open => Invitable::default(),
        (Account::SignedIn(me), Some(friends)) if me.profile.is_some() => Invitable::Ready(
            friends
                .friends
                .iter()
                .map(|friend| FriendLine {
                    handle: friend.profile.handle.clone(),
                    name: friend.profile.display_name.clone().into(),
                    avatar: friend.profile.avatar_url.clone().map(Into::into),
                    status: status(&friend.profile.handle, friend.now_playing.as_ref()),
                })
                .collect(),
        ),
        (Account::SignedIn(_), None) => Invitable::Loading,
        _ => Invitable::SignedOut,
    };
    let failure = (stage == Stage::Idle)
        .then(|| jam.events.back())
        .flatten()
        .filter(|raised| raised.seq > dismissed && ends_the_jam(&raised.event))
        .map(|raised| Failure {
            seq: raised.seq,
            text: raised.event.message().into(),
            retry: !matches!(raised.event, JamEvent::BadCode),
        });
    Model {
        stage,
        code: jam.code.clone().unwrap_or_default().into(),
        members,
        count,
        invites,
        friends,
        inviting: social.inviting,
        failure,
    }
}

/// An event that leaves the page without a jam and deserves a line under the buttons (besides the notice).
fn ends_the_jam(event: &JamEvent) -> bool {
    matches!(event, JamEvent::BadCode | JamEvent::Rejected(_) | JamEvent::Closed(_))
}

/// The page's rows. Pure.
fn rows(model: &Model) -> Vec<Row> {
    let mut rows = Vec::new();
    match model.stage {
        Stage::Idle => {
            if !model.invites.is_empty() {
                rows.push(Row::InvitesHeading(model.invites.len()));
                rows.extend((0..model.invites.len()).map(Row::Invite));
            }
            rows.push(Row::Start);
        }
        Stage::Connecting => rows.push(Row::Room),
        Stage::Open => {
            rows.extend([Row::Room, Row::MembersHeading]);
            rows.extend((0..model.members.len()).map(Row::Member));
            rows.push(Row::InviteHeading);
            match &model.friends {
                Invitable::SignedOut => rows.push(Row::Note(Line::SignIn)),
                Invitable::Loading => rows.push(Row::Note(Line::Loading)),
                Invitable::Ready(friends) if friends.is_empty() => rows.push(Row::Note(Line::NoFriends)),
                Invitable::Ready(friends) => {
                    rows.extend((0..friends.len()).map(Row::Friend));
                    rows.push(Row::Send);
                }
            }
        }
    }
    rows
}

/// The last way a jam start was tried: «Riprova» redoes that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Attempt {
    Create,
    Join,
}

/// The «Riprova» command, with the fields as they are now. Without a known attempt (the jam was started by another
/// frontend) one joins if the code is valid, otherwise one creates.
fn retry(attempt: Option<Attempt>, name: &str, code: &str) -> JamCmd {
    let attempt = attempt.unwrap_or(if jam::valid_code(code) { Attempt::Join } else { Attempt::Create });
    match attempt {
        Attempt::Create => JamCmd::Create { name: name.to_owned() },
        Attempt::Join => JamCmd::Join { code: code.to_owned(), name: name.to_owned() },
    }
}

/// «Entra» on an invitation: the invitation is removed (also from the server) and one joins the room; if already in a
/// jam, one stays there, with the usual notice.
fn accept(code: &str, active: bool, name: &str) -> Result<(SocialCmd, JamCmd), Notice> {
    if active {
        return Err(Notice::info("Sei già in una jam: esci prima da quella"));
    }
    Ok((
        SocialCmd::DismissInvite(code.to_owned()),
        JamCmd::Join { code: code.to_owned(), name: name.to_owned() },
    ))
}

/// Chooses a friend to invite or removes them from the choice; no more than the room's seats.
fn toggle(chosen: &mut Vec<String>, handle: &str) {
    if let Some(at) = chosen.iter().position(|h| h == handle) {
        chosen.remove(at);
    } else if chosen.len() < MAX_MEMBERS {
        chosen.push(handle.to_owned());
    }
}

/// The invitation to the chosen friends, if it can be sent.
fn invite(chosen: &[String], inviting: bool) -> Option<SocialCmd> {
    (!chosen.is_empty() && !inviting).then(|| SocialCmd::InviteToJam(chosen.to_vec()))
}

/// «N scelti» (empty if none).
fn chosen_label(chosen: usize) -> SharedString {
    match chosen {
        0 => SharedString::default(),
        1 => "1 scelto".into(),
        n => format!("{n} scelti").into(),
    }
}

pub struct JamPage {
    core: Entity<CoreModel>,
    model: Model,
    rows: Vec<Row>,
    /// The friends chosen for the invitation (usernames); forgotten when the jam ends or the invitations leave.
    chosen: Vec<String>,
    name: Entity<SearchField>,
    code: Entity<SearchField>,
    /// The code written is valid: «Entra» is lit.
    code_ok: bool,
    attempt: Option<Attempt>,
    /// The last jam event left behind (see `model`).
    dismissed: u64,
    /// The last social event read (for «inviti mandati», which empties the choice).
    social_seen: u64,
    list: ListState,
    /// The second column on a wide page (the friends to invite); empty otherwise.
    right: ListState,
    /// Rows before `right` starts: all of them while the page is narrow.
    split: usize,
    frame: PageFrame,
    menu: QuickMenu<MenuTarget>,
    _changes: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuTarget {
    Invite(usize),
    Friend(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JamQuick {
    Profile,
    Copy,
    Accept,
    Dismiss,
    ToggleSelect,
    InviteNow,
}

impl EventEmitter<PageEvent> for JamPage {}

/// From this page width (dp) a room lays its cards in two columns.
const WIDE_PAGE: f32 = 1200.0;
/// The widest column of a room, and of the start and connecting stages (a form).
const WIDE_COLUMN: f32 = 1240.0;
const FORM_COLUMN: f32 = 920.0;

/// A form field: 40 dp, no icons; every key and Enter return to the page after the field has
/// finished its update (`App::defer`: the field is still borrowed while it calls).
fn field(
    page: &WeakEntity<JamPage>,
    id: &'static str,
    placeholder: &'static str,
    submit: Option<Attempt>,
    cx: &mut Context<JamPage>,
    shape: impl FnOnce(SearchField) -> SearchField,
) -> Entity<SearchField> {
    let (edited, submitted) = (page.clone(), page.clone());
    cx.new(|cx| {
        let field =
            shape(SearchField::new(id, placeholder, cx).plain().large()).on_change(move |_, _, cx| {
                let page = edited.clone();
                cx.defer(move |cx| {
                    page.update(cx, |page, cx| page.edited(cx)).ok();
                });
            });
        match submit {
            Some(attempt) => field.on_submit(move |_, _, cx| {
                let page = submitted.clone();
                cx.defer(move |cx| {
                    page.update(cx, |page, cx| page.start(attempt, cx)).ok();
                });
            }),
            None => field,
        }
    })
}

impl JamPage {
    pub fn new(core: Entity<CoreModel>, cx: &mut Context<Self>) -> Self {
        let page = cx.entity().downgrade();
        let name = field(&page, "jam-name", "Il tuo nome (facoltativo)", Some(Attempt::Create), cx, |f| {
            f.sanitize(line_chars).max_chars(MAX_NAME_CHARS)
        });
        let code = field(&page, "jam-code", "Codice di 6 caratteri", Some(Attempt::Join), cx, |f| {
            f.sanitize(code_chars).max_chars(CODE_LEN)
        });
        let changes = cx.subscribe(&core, |this, core, changed: &Changed, cx| {
            if changed.jam || changed.social {
                this.core_changed(&core, cx);
            }
        });
        let (jam, social) = (core.read(cx).jam_view(), core.read(cx).social_view());
        let model = model(&jam, &social, 0);
        let rows = rows(&model);
        let rows_len = rows.len();
        let list = ListState::new(rows.len(), ListAlignment::Top, px(4.0 * crate::md::ROW_H));
        Self {
            core,
            model,
            rows,
            chosen: Vec::new(),
            name,
            code,
            code_ok: false,
            attempt: None,
            dismissed: 0,
            social_seen: social.events.back().map_or(0, |raised| raised.seq),
            list,
            right: ListState::new(0, ListAlignment::Top, px(4.0 * crate::md::ROW_H)),
            split: rows_len,
            frame: PageFrame::default(),
            menu: QuickMenu::new(cx),
            _changes: changes,
        }
    }

    /// The page comes into view (`Shell::page_shown`).
    pub fn enter(&mut self, rise: bool, cx: &mut Context<Self>) {
        self.frame.enter(rise, cx);
        cx.notify();
    }

    fn set_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if frame != self.frame.frame {
            self.frame.frame = frame;
            self.relist();
            cx.notify();
        }
    }

    /// Two columns on a wide page in a room: the room and its people on the left, the friends to invite on
    /// the right.
    fn wide(&self) -> bool {
        self.model.stage == Stage::Open && self.frame.frame.inner + 2.0 * self.frame.margin() >= WIDE_PAGE
    }

    /// Splits the rows into the columns for the width and measures both lists again.
    fn relist(&mut self) {
        let split = if self.wide() {
            self.rows.iter().position(|row| matches!(row, Row::InviteHeading)).unwrap_or(self.rows.len())
        } else {
            self.rows.len()
        };
        if split != self.split || self.right.item_count() != self.rows.len() - split {
            self.split = split;
            self.list.reset(split);
            self.right.reset(self.rows.len() - split);
        }
    }

    fn core_changed(&mut self, core: &Entity<CoreModel>, cx: &mut Context<Self>) {
        let (jam, social) = (core.read(cx).jam_view(), core.read(cx).social_view());
        let mut dirty = false;
        // Invitations sent: the choice is emptied.
        let seen = self.social_seen;
        if social
            .events
            .iter()
            .any(|raised| raised.seq > seen && matches!(raised.event, SocialEvent::InvitesSent(_)))
            && !self.chosen.is_empty()
        {
            self.chosen.clear();
            dirty = true;
        }
        self.social_seen = social.events.back().map_or(seen, |raised| raised.seq.max(seen));
        if !jam.is_active() && !self.chosen.is_empty() {
            self.chosen.clear();
            dirty = true;
        }
        dirty |= self.rebuild(&jam, &social);
        if dirty {
            cx.notify();
        }
    }

    /// Redoes the model; `true` if it changed (and then the list is measured again).
    fn rebuild(&mut self, jam: &JamView, social: &SocialView) -> bool {
        let model = model(jam, social, self.dismissed);
        if model == self.model {
            return false;
        }
        let same_stage = model.stage == self.model.stage;
        self.model = model;
        let (old_split, old_right) = (self.split, self.right.item_count());
        self.rows = rows(&self.model);
        if same_stage {
            // The same state (a friend changes track, a person comes in): the lists are measured again and
            // stay where they were scrolled.
            let split = if self.wide() {
                self.rows.iter().position(|row| matches!(row, Row::InviteHeading)).unwrap_or(self.rows.len())
            } else {
                self.rows.len()
            };
            let (top, right_top) = (self.list.logical_scroll_top(), self.right.logical_scroll_top());
            self.split = split;
            self.list.splice(0..old_split, split);
            self.right.splice(0..old_right, self.rows.len() - split);
            if top.item_ix < split {
                self.list.scroll_to(top);
            }
            if right_top.item_ix < self.rows.len() - split {
                self.right.scroll_to(right_top);
            }
        } else {
            self.menu.clear();
            self.split = self.rows.len();
            self.list.reset(self.rows.len());
            self.right.reset(0);
            self.relist();
        }
        true
    }

    fn rebuild_now(&mut self, cx: &mut Context<Self>) {
        let (jam, social) = (self.core.read(cx).jam_view(), self.core.read(cx).social_view());
        if self.rebuild(&jam, &social) {
            cx.notify();
        }
    }

    /// Something was typed in a field: «Entra» follows the code and the error shown is left.
    fn edited(&mut self, cx: &mut Context<Self>) {
        let ok = jam::valid_code(self.code.read(cx).text());
        if ok != self.code_ok {
            self.code_ok = ok;
            cx.notify();
        }
        if let Some(failure) = &self.model.failure {
            self.dismissed = failure.seq;
            self.rebuild_now(cx);
        }
    }

    /// The name written (empty: the core uses the profile's).
    fn typed_name(&self, cx: &gpui::App) -> String {
        self.name.read(cx).text().trim().to_owned()
    }

    /// «Crea una jam», «Entra» or Enter in a field.
    fn start(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        if self.model.stage != Stage::Idle {
            return;
        }
        // An incomplete code (Enter in the field: the button is off) is refused by the core, with its
        // notice and the line under the buttons.
        let code = self.code.read(cx).text().to_owned();
        self.attempt = Some(attempt);
        let command = retry(Some(attempt), &self.typed_name(cx), &code);
        self.send(command, cx);
    }

    /// Sends a command that starts the jam: the earlier error is left.
    fn send(&mut self, command: JamCmd, cx: &mut Context<Self>) {
        if let Some(failure) = &self.model.failure {
            self.dismissed = failure.seq;
        }
        self.core.read(cx).jam(command);
        self.rebuild_now(cx);
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        let code = self.code.read(cx).text().to_owned();
        let command = retry(self.attempt, &self.typed_name(cx), &code);
        self.send(command, cx);
    }

    fn accept_invite(&mut self, code: &str, cx: &mut Context<Self>) {
        let active = self.model.stage != Stage::Idle;
        match accept(code, active, &self.typed_name(cx)) {
            Ok((dismiss, join)) => {
                self.core.read(cx).social(dismiss);
                self.attempt = Some(Attempt::Join);
                self.send(join, cx);
            }
            Err(notice) => cx.emit(PageEvent::Notice(notice)),
        }
    }

    fn toggle_friend(&mut self, handle: &str, cx: &mut Context<Self>) {
        toggle(&mut self.chosen, handle);
        cx.notify();
    }

    fn send_invites(&mut self, cx: &mut Context<Self>) {
        if let Some(command) = invite(&self.chosen, self.model.inviting) {
            self.core.read(cx).social(command);
        }
    }

    fn copy_code(&mut self, cx: &mut Context<Self>) {
        if self.model.code.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.model.code.to_string()));
        cx.emit(PageEvent::Notice(Notice::info("Codice copiato")));
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu.close(window, cx);
        cx.notify();
    }

    fn quick_action(
        &mut self,
        target: MenuTarget,
        action: JamQuick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu.close(window, cx);
        cx.notify();
        match target {
            MenuTarget::Invite(ix) => {
                let Some(invite) = self.model.invites.get(ix) else { return };
                let (code, handle) = (invite.code.clone(), invite.handle.clone());
                match action {
                    JamQuick::Profile => cx.emit(PageEvent::OpenProfile(handle)),
                    JamQuick::Copy => copy_handle(&handle, cx),
                    JamQuick::Accept => self.accept_invite(&code, cx),
                    JamQuick::Dismiss => self.core.read(cx).social(SocialCmd::DismissInvite(code)),
                    JamQuick::ToggleSelect | JamQuick::InviteNow => {}
                }
            }
            MenuTarget::Friend(ix) => {
                let Invitable::Ready(friends) = &self.model.friends else { return };
                let Some(friend) = friends.get(ix) else { return };
                let handle = friend.handle.clone();
                match action {
                    JamQuick::Profile => cx.emit(PageEvent::OpenProfile(handle)),
                    JamQuick::Copy => copy_handle(&handle, cx),
                    JamQuick::ToggleSelect => self.toggle_friend(&handle, cx),
                    JamQuick::InviteNow => self.core.read(cx).social(SocialCmd::InviteToJam(vec![handle])),
                    JamQuick::Accept | JamQuick::Dismiss => {}
                }
            }
        }
    }

    fn quick_panel(&self, target: MenuTarget, cx: &mut Context<Self>) -> Option<MenuPanel> {
        let item = |id: &'static str, label: &'static str, icon: &'static str, action: JamQuick| {
            MenuItem::new(id, label).icon(icon).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| this.quick_action(target, action, window, cx),
            ))
        };
        match target {
            MenuTarget::Invite(ix) => {
                self.model.invites.get(ix)?;
                Some(
                    MenuPanel::new()
                        .item(item(
                            "jam-quick-profile",
                            "Apri profilo",
                            sprite::ICON_ACCOUNT,
                            JamQuick::Profile,
                        ))
                        .item(item("jam-quick-copy", "Copia nome utente", sprite::ICON_COPY, JamQuick::Copy))
                        .separator()
                        .item(item("jam-quick-accept", "Entra", sprite::ICON_CHECK, JamQuick::Accept))
                        .item(item("jam-quick-dismiss", "Ignora", sprite::ICON_CLOSE, JamQuick::Dismiss)),
                )
            }
            MenuTarget::Friend(ix) => {
                let Invitable::Ready(friends) = &self.model.friends else { return None };
                let friend = friends.get(ix)?;
                let chosen = self.chosen.contains(&friend.handle);
                let (select_label, select_icon) = if chosen {
                    ("Togli dalla selezione", sprite::ICON_CLOSE)
                } else {
                    ("Scegli", sprite::ICON_CHECK)
                };
                Some(
                    MenuPanel::new()
                        .item(item(
                            "jam-quick-profile",
                            "Apri profilo",
                            sprite::ICON_ACCOUNT,
                            JamQuick::Profile,
                        ))
                        .item(item("jam-quick-copy", "Copia nome utente", sprite::ICON_COPY, JamQuick::Copy))
                        .separator()
                        .item(item("jam-quick-select", select_label, select_icon, JamQuick::ToggleSelect))
                        .item(
                            item(
                                "jam-quick-invite",
                                "Invita nella jam",
                                sprite::ICON_PEOPLE,
                                JamQuick::InviteNow,
                            )
                            .disabled(self.model.inviting),
                        ),
                )
            }
        }
    }

    fn item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let element = self.row(ix, window, cx);
        // One step per block: a heading or a card starts one.
        let section = 1 + self
            .rows
            .iter()
            .take(ix + 1)
            .filter(|row| {
                matches!(
                    row,
                    Row::InvitesHeading(_)
                        | Row::Start
                        | Row::Room
                        | Row::MembersHeading
                        | Row::InviteHeading
                )
            })
            .count();
        self.frame.wrap(element, section, window)
    }

    /// Row `at` on its slab: people of one kind share it.
    fn on_slab(&self, at: usize, row: impl IntoElement) -> AnyElement {
        let on_slab = |row: &Row| matches!(row, Row::Invite(_) | Row::Member(_) | Row::Friend(_));
        self.frame.slab_row(&self.rows, at, on_slab, row)
    }

    fn row(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(at).copied() else { return div().into_any_element() };
        let margin = self.frame.margin();
        match row {
            Row::InvitesHeading(count) => {
                title_meta_at("Inviti".into(), count.to_string().into(), margin).into_any_element()
            }
            Row::Invite(ix) => {
                let row = self.invite_row(ix, cx);
                self.on_slab(at, row)
            }
            Row::Start => self.start_card(cx),
            Row::Room => self.room_card(window, cx),
            Row::MembersHeading => {
                title_meta_at("Persone".into(), self.model.count.clone(), margin).into_any_element()
            }
            Row::Member(ix) => match self.model.members.get(ix) {
                Some(member) => {
                    // `psytify_core::jam::Member` carries only `id` and display `name` (no username handle),
                    // so room members have no profile/copy menu (and `you` is skipped).
                    let line = if member.you { "Tu" } else { "Nella jam" };
                    self.on_slab(
                        at,
                        PersonRow::new(("jam-member", ix), member.name.clone(), Status::Plain(line.into())),
                    )
                }
                None => div().into_any_element(),
            },
            Row::InviteHeading => {
                title_meta_at("Invita amici".into(), chosen_label(self.chosen.len()), margin)
                    .into_any_element()
            }
            Row::Friend(ix) => {
                let row = self.friend_row(ix, cx);
                self.on_slab(at, row)
            }
            Row::Note(line) => {
                note_at(div().type_role(TYPE_BODY).text_color(col(TEXT_SECONDARY)).child(line.text()), margin)
                    .into_any_element()
            }
            Row::Send => note_at(
                Button::new("jam-invite-send", "Invia l'invito")
                    .primary()
                    .icon(sprite::ICON_USER_PLUS)
                    .loading(self.model.inviting)
                    .disabled(self.chosen.is_empty() || self.model.inviting)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_invites(cx))),
                margin,
            )
            .into_any_element(),
        }
    }

    fn invite_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(invite) = self.model.invites.get(ix) else { return div().into_any_element() };
        let (join, dismiss) = (invite.code.clone(), invite.code.clone());
        let row = PersonRow::new(("jam-invite", ix), invite.name.clone(), Status::Plain(invite.line.clone()))
            .on_menu(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.menu.open(MenuTarget::Invite(ix), event.position(), window, cx);
                cx.notify();
            }))
            .action(
                Button::new(("jam-invite-join", ix), "Entra")
                    .secondary()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.accept_invite(&join, cx))),
            )
            .action(Button::new(("jam-invite-dismiss", ix), "Ignora").ghost().on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.core.read(cx).social(SocialCmd::DismissInvite(dismiss.clone()));
                },
            )));
        row.into_any_element()
    }

    fn friend_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Invitable::Ready(friends) = &self.model.friends else { return div().into_any_element() };
        let Some(friend) = friends.get(ix) else { return div().into_any_element() };
        let chosen = self.chosen.contains(&friend.handle);
        let handle = friend.handle.clone();
        let button = if chosen {
            Button::new(("jam-friend", ix), "Scelto").primary().icon(sprite::ICON_CHECK)
        } else {
            Button::new(("jam-friend", ix), "Scegli").secondary()
        };
        PersonRow::new(("jam-friend-row", ix), friend.name.clone(), friend.status.clone())
            .avatar(friend.avatar.clone())
            .on_menu(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.menu.open(MenuTarget::Friend(ix), event.position(), window, cx);
                cx.notify();
            }))
            .action(
                button.on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_friend(&handle, cx)),
                ),
            )
            .into_any_element()
    }

    /// To start a jam: the poster with «Crea una jam», then the quiet form with the name and a friend's code,
    /// the error and «Riprova».
    fn start_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let margin = self.frame.margin();
        let poster = Poster::new(
            "jam-poster",
            self.frame.frame.inner,
            Cast::Crowd,
            "Ascoltate insieme",
            format!("Fino a {MAX_MEMBERS} persone sulla stessa coda, ognuna dal proprio dispositivo."),
        )
        .action(
            Button::new("jam-create", "Crea una jam")
                .primary()
                .large()
                .icon(sprite::ICON_PLUS)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(Attempt::Create, cx))),
        );
        let card = |title: &'static str, content: gpui::Div| {
            div().flex_1().min_w(dp(300.0)).child(
                Card::new()
                    .child(
                        div().pb(dp(SPACE_3)).display(CARD_TITLE).text_color(md::on_surface()).child(title),
                    )
                    .child(content),
            )
        };
        let join = div()
            .flex()
            .items_center()
            .gap(dp(SPACE_3))
            .child(div().flex_1().min_w_0().child(self.code.clone()))
            .child(
                Button::new("jam-join", "Entra")
                    .primary()
                    .disabled(!self.code_ok)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(Attempt::Join, cx))),
            );
        let mut body = div().flex().flex_col().gap(dp(SPACE_5)).child(
            div()
                .flex()
                .flex_wrap()
                .gap(dp(GAP))
                .child(card("Hai un codice?", join))
                .child(card("Come ti vedono gli altri", div().child(self.name.clone()))),
        );
        if let Some(failure) = &self.model.failure {
            let mut line = div().flex().items_center().gap(dp(SPACE_5)).child(
                div().flex_1().type_role(TYPE_BODY).text_color(col(TEXT_ERROR)).child(failure.text.clone()),
            );
            if failure.retry {
                line = line.child(
                    Button::new("jam-retry", "Riprova")
                        .table()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.retry(cx))),
                );
            }
            body = body.child(line);
        }
        div()
            .w_full()
            .px(dp(margin))
            .pt(dp(SPACE_6))
            .pb(dp(SPACE_5))
            .flex()
            .flex_col()
            .gap(dp(SPACE_6))
            .child(poster)
            .child(body)
            .into_any_element()
    }

    /// The room: its code, printed large on a slab with «Copia», the line under it and who is in. While connecting: the
    /// loader and «Connessione in corso…».
    fn room_card(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.model.stage == Stage::Connecting {
            return padded(
                Card::new().child(
                    div().flex().items_center().gap(dp(SPACE_4)).child(LoadingIndicator::new()).child(
                        div()
                            .type_role(TYPE_BODY)
                            .text_color(col(TEXT_SECONDARY))
                            .child("Connessione in corso…"),
                    ),
                ),
                self.frame.margin(),
            )
            .into_any_element();
        }
        let code =
            if self.model.code.is_empty() { SharedString::from("…") } else { self.model.code.clone() };
        let avatars = self.model.members.iter().enumerate().map(|(ix, member)| {
            let name = if member.you { format!("{} (tu)", member.name) } else { member.name.to_string() };
            with_tooltip(
                div()
                    .id(("jam-avatar", ix))
                    .flex_none()
                    .child(Cover::new(ART_ROW).named(member.name.clone()).circle()),
                name,
                None,
            )
        });
        // A code to read out and to type: as large as the page.
        let size = POSTER.at((self.frame.frame.inner / 7.0).clamp(56.0, 108.0));
        let body = div()
            .flex()
            .flex_col()
            .gap(dp(SPACE_3))
            .child(live_kicker("Codice", true))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(dp(SPACE_5))
                    .child(div().display(size).text_color(md::on_surface()).child(code))
                    .child(
                        Button::new("jam-copy", "Copia")
                            .primary()
                            .large()
                            .icon(sprite::ICON_COPY)
                            .disabled(self.model.code.is_empty())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.copy_code(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(dp(SPACE_4))
                    .child(
                        div()
                            .type_role(TYPE_BODY)
                            .text_color(md::soft())
                            .child("Condividilo con chi vuoi far entrare. Vale finché la jam è aperta."),
                    )
                    .child(
                        div().flex().items_center().gap(dp(SPACE_2)).children(avatars).child(
                            div()
                                .pl(dp(SPACE_2))
                                .type_role(TYPE_META)
                                .text_color(md::soft())
                                .child(self.model.count.clone()),
                        ),
                    ),
            );
        padded(Card::new().child(body), self.frame.margin()).into_any_element()
    }
}

/// A card of the page at the frame margin (the page's own column limits its width).
fn padded(card: Card, margin: f32) -> gpui::Div {
    div().w_full().px(dp(margin)).pt(dp(SPACE_5)).pb(dp(SPACE_5)).child(card)
}

impl Render for JamPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame.begin(window, Some(&self.list));
        let meta = match self.model.stage {
            Stage::Idle => "La stessa musica, nello stesso momento",
            Stage::Connecting => "Connessione in corso…",
            Stage::Open => "Collegato alla stanza",
        };
        let mut title = PageTitle::screen("Jam").margin(self.frame.margin()).meta(meta);
        if self.model.stage != Stage::Idle {
            title =
                title.action(Button::new("jam-leave", "Esci dalla jam").table().on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.core.read(cx).jam(JamCmd::Leave)),
                ));
        }
        let lists = if self.wide() {
            let split = self.split;
            // Each column keeps its own margin, so the gutter between them is two margins.
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(
                    div().flex_1().min_w_0().h_full().child(
                        list(
                            self.list.clone(),
                            cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
                        )
                        .size_full(),
                    ),
                )
                .child(
                    div().flex_1().min_w_0().h_full().child(
                        list(
                            self.right.clone(),
                            cx.processor(move |this: &mut Self, ix: usize, window, cx| {
                                this.item(split + ix, window, cx)
                            }),
                        )
                        .size_full(),
                    ),
                )
        } else {
            div().flex_1().min_h_0().child(
                list(
                    self.list.clone(),
                    cx.processor(|this: &mut Self, ix: usize, window, cx| this.item(ix, window, cx)),
                )
                .size_full(),
            )
        };
        // Title and cards share one column: a room opens up to two, the other stages stay as wide as a form.
        let max_w = if self.model.stage == Stage::Open { WIDE_COLUMN } else { FORM_COLUMN };
        let page = div().relative().size_full().child(
            div()
                .relative()
                .h_full()
                .w_full()
                .max_w(dp(max_w))
                .flex()
                .flex_col()
                .child(self.frame.measure(cx.entity().downgrade(), Self::set_frame))
                .child(self.frame.wrap(title.into_any_element(), 0, window))
                .child(lists),
        );
        if let Some((&target, at)) = self.menu.current()
            && let Some(panel) = self.quick_panel(target, cx)
        {
            attach_menu(page, "jam-menu", at, self.menu.focus(), panel, Self::close_menu, window, cx)
        } else {
            page
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;

    use psytify_core::api::Me;
    use psytify_core::api::social::{Friend, Friends, JamInvite, MyProfile, Profile};
    use psytify_core::catalog::Load;
    use psytify_core::jam::Member;
    use psytify_core::snapshot::JamRaised;
    use uuid::Uuid;

    use super::*;

    fn signed_in(friends: Load<Arc<Friends>>) -> SocialView {
        let me = Me {
            user_id: "u".to_owned(),
            admin: false,
            profile: Some(MyProfile {
                handle: "psy".to_owned(),
                display_name: "Psy".to_owned(),
                avatar_url: None,
                share_activity: true,
            }),
        };
        SocialView { account: Account::SignedIn(me), friends, ..SocialView::default() }
    }

    fn friend(handle: &str) -> Friend {
        Friend {
            profile: Profile {
                handle: handle.to_owned(),
                display_name: handle.to_uppercase(),
                avatar_url: None,
            },
            now_playing: None,
        }
    }

    fn open(members: &[&str], you: usize) -> JamView {
        let members: Vec<Member> = members
            .iter()
            .enumerate()
            .map(|(ix, name)| Member { id: Uuid::from_u128(ix as u128 + 1), name: (*name).to_owned() })
            .collect();
        JamView {
            phase: JamPhase::Open,
            code: Some("K7Q2MX".to_owned()),
            you: Some(Uuid::from_u128(you as u128 + 1)),
            members: Arc::from(members),
            events: Arc::default(),
        }
    }

    fn raised(seq: u64, event: JamEvent) -> JamView {
        JamView { events: Arc::new(VecDeque::from([JamRaised { seq, event }])), ..JamView::default() }
    }

    #[test]
    fn the_code_keeps_letters_and_digits_in_upper_case() {
        assert_eq!(code_chars("k7q-2 mx"), "K7Q2MX");
        assert_eq!(code_chars("àb!c\n"), "BC");
        assert!(jam::valid_code(&code_chars("k7q2mx")));
        assert!(!jam::valid_code(&code_chars("k7q2m")));
    }

    #[test]
    fn without_a_jam_the_invites_come_before_the_start_card() {
        let mut social = signed_in(Load::Idle);
        assert_eq!(rows(&model(&JamView::default(), &social, 0)), vec![Row::Start]);
        social.jam_invites = Arc::from(vec![JamInvite {
            code: "K7Q2MX".to_owned(),
            from_handle: "luca".to_owned(),
            from_name: "Luca".to_owned(),
        }]);
        let model = model(&JamView::default(), &social, 0);
        assert_eq!(rows(&model), vec![Row::InvitesHeading(1), Row::Invite(0), Row::Start]);
        assert_eq!(model.invites[0].handle, "luca");
        assert_eq!(model.invites[0].line, "@luca ti invita in una jam");
        // Already in a jam the invitations are not shown.
        let model = super::model(&open(&["Psy"], 0), &social, 0);
        assert!(!rows(&model).contains(&Row::Invite(0)));
    }

    #[test]
    fn connecting_shows_only_the_room_card() {
        let connecting = JamView { phase: JamPhase::Connecting, ..JamView::default() };
        let model = model(&connecting, &SocialView::default(), 0);
        assert_eq!(model.stage, Stage::Connecting);
        assert_eq!(rows(&model), vec![Row::Room]);
    }

    #[test]
    fn in_a_jam_the_members_mark_you_and_the_friends_can_be_invited() {
        let friends = Friends { friends: vec![friend("luca"), friend("sara")], ..Friends::default() };
        let social = signed_in(Load::Ready(Arc::new(friends)));
        let model = model(&open(&["Luca", "Psy", "Sara"], 1), &social, 0);
        assert_eq!(model.count, "3 di 8");
        assert_eq!(model.code, "K7Q2MX");
        let you: Vec<bool> = model.members.iter().map(|m| m.you).collect();
        assert_eq!(you, vec![false, true, false]);
        assert_eq!(
            rows(&model),
            vec![
                Row::Room,
                Row::MembersHeading,
                Row::Member(0),
                Row::Member(1),
                Row::Member(2),
                Row::InviteHeading,
                Row::Friend(0),
                Row::Friend(1),
                Row::Send
            ]
        );
        // Without sign-in, loading or without friends: a line that says so, no «Invia».
        let tail = |social: &SocialView| rows(&super::model(&open(&["Psy"], 0), social, 0)).pop();
        assert_eq!(tail(&SocialView::default()), Some(Row::Note(Line::SignIn)));
        assert_eq!(tail(&signed_in(Load::Loading)), Some(Row::Note(Line::Loading)));
        assert_eq!(tail(&signed_in(Load::Ready(Arc::default()))), Some(Row::Note(Line::NoFriends)));
    }

    #[test]
    fn an_error_that_ended_the_jam_shows_until_left_behind() {
        let social = SocialView::default();
        let closed = raised(4, JamEvent::Closed("Connessione persa".to_owned()));
        let failure = model(&closed, &social, 0).failure.expect("la jam chiusa si dice");
        assert_eq!((failure.seq, failure.text.as_ref(), failure.retry), (4, "Connessione persa", true));
        assert!(model(&closed, &social, 4).failure.is_none(), "lasciato scrivendo o ripartendo");
        let bad = model(&raised(2, JamEvent::BadCode), &social, 0).failure.expect("codice sbagliato");
        assert!(!bad.retry, "un codice sbagliato si corregge, non si riprova");
        assert!(model(&raised(3, JamEvent::Left), &social, 0).failure.is_none());
        assert!(model(&raised(3, JamEvent::TracksMissing), &social, 0).failure.is_none());
        // In the room a refusal is only a notice.
        let mut busy = open(&["Psy"], 0);
        busy.events = raised(5, JamEvent::Rejected("Troppi cambiamenti".to_owned())).events;
        assert!(model(&busy, &social, 0).failure.is_none());
    }

    #[test]
    fn retry_repeats_the_last_attempt_with_the_fields_of_now() {
        let create = retry(Some(Attempt::Create), "Psy", "K7Q2MX");
        assert!(matches!(create, JamCmd::Create { name } if name == "Psy"));
        let join = retry(Some(Attempt::Join), "", "K7Q2MX");
        assert!(matches!(join, JamCmd::Join { code, name } if code == "K7Q2MX" && name.is_empty()));
        // Without a known attempt: join if the code is valid, otherwise create.
        assert!(matches!(retry(None, "", "K7Q2MX"), JamCmd::Join { .. }));
        assert!(matches!(retry(None, "", "K7Q"), JamCmd::Create { .. }));
    }

    #[test]
    fn accepting_an_invite_dismisses_it_and_joins_unless_already_in_a_jam() {
        let (dismiss, join) = accept("K7Q2MX", false, "Psy").expect("si entra");
        assert!(matches!(dismiss, SocialCmd::DismissInvite(code) if code == "K7Q2MX"));
        assert!(matches!(join, JamCmd::Join { code, name } if code == "K7Q2MX" && name == "Psy"));
        let refused = accept("K7Q2MX", true, "").expect_err("già in una jam");
        assert_eq!(refused, Notice::info("Sei già in una jam: esci prima da quella"));
    }

    #[test]
    fn choosing_friends_has_a_cap_and_sending_needs_someone() {
        let mut chosen = Vec::new();
        assert!(invite(&chosen, false).is_none());
        toggle(&mut chosen, "luca");
        toggle(&mut chosen, "sara");
        toggle(&mut chosen, "luca");
        assert_eq!(chosen, ["sara"]);
        assert!(matches!(invite(&chosen, false), Some(SocialCmd::InviteToJam(h)) if h == ["sara"]));
        assert!(invite(&chosen, true).is_none(), "non mentre gli inviti partono");
        for n in 0..20 {
            toggle(&mut chosen, &format!("amico{n}"));
        }
        assert_eq!(chosen.len(), MAX_MEMBERS, "non più dei posti della stanza");
        assert_eq!(chosen_label(0), "");
        assert_eq!(chosen_label(1), "1 scelto");
        assert_eq!(chosen_label(3), "3 scelti");
    }
}
