//! Collaborative playlists state domain (`core/src/collab.rs` + Worker `/api/v1/collab/...`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use uuid::Uuid;

use crate::api::Track;
use crate::catalog::Load;
use crate::collab::{
    CollabBinding, CollabBundle, CollabClient, CollabContributor, CollabError, CollabRole, CollabStore,
    InvitePreview, PublicPlaylist, PublishRequest, Published, RevokeOutcome, collab_invite_url,
    effective_handle, is_valid_handle, is_valid_slug, playlist_share_link, share_host,
};
use crate::config::{self, MAX_PLAYLISTS, Playlist};
use crate::deep_link::valid_code;
use crate::effect::{self, Effect};
use crate::state::library::LibraryCmd;

const EVENTS: usize = 32;
const BUSY_MESSAGE: &str = "La playlist si sta aggiornando sul sito di condivisione: riprova tra un attimo.";

/// Commands for collaborative playlists and shared playlist links.
#[derive(Debug, Clone)]
pub enum CollabCmd {
    /// Publishes a playlist (if needed) and generates/returns its collaborative invite link.
    CreateInvite { id: Uuid },
    /// Rotates the invite code (owner only).
    RotateInvite { id: Uuid },
    /// Looks an invite code up (public, joins nobody) and publishes what it is for in
    /// [`CollabView::invite_preview`] and as [`CollabEvent::InvitePreviewed`]. Every link that carries an
    /// invite ends here: only the person's confirmation sends [`CollabCmd::AcceptInvite`].
    PreviewInvite { code: String },
    /// The person said no (or closed the question): the preview goes away.
    DismissInvite,
    /// Joins with an invite code. Sent only by the confirmation of a preview, never by a link.
    AcceptInvite { code: String },
    /// Refreshes contributors and remote tracks for a collaborative playlist.
    Refresh(Uuid),
    /// Owner-only: revokes a collaborator by handle.
    RevokeCollaborator { id: Uuid, handle: String },
    /// Opens a shared playlist (`psytify://playlist/<handle>/<id>`) from the Worker.
    OpenShared { handle: String, id: Uuid },
    /// Publishes a playlist so its public link (`/p/<handle>/<name>`) resolves. A frontend that already knows
    /// the link ([`CollabView::share_url`] with a name in it) copies it right away; otherwise it waits for
    /// [`CollabEvent::Shared`], which carries it. The failure (Worker down) comes back as an event.
    Share { id: Uuid },
    /// Lists a playlist on the owner's profile (`public`) or takes it off. A playlist not yet on the share
    /// site is published first.
    SetPublic { id: Uuid, public: bool },
    /// Asks for the playlists `handle` lists on their profile: [`CollabView::profile_playlists`].
    LoadPublicPlaylists { handle: String },
    /// Looks up the playlist a name link (`/p/<handle>/<slug>`) points at; [`CollabEvent::PlaylistResolved`]
    /// says which one it is.
    ResolveSlug { handle: String, slug: String },
}

/// Public summary of a collaborative playlist binding exposed in [`CollabView`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabInfo {
    pub local_playlist_id: Uuid,
    pub remote_playlist_id: Uuid,
    pub owner_handle: String,
    pub invite_code: Option<String>,
    pub invite_url: Option<String>,
    /// The readable part of the public link; `None` for a playlist shared before names were in the link.
    pub slug: Option<String>,
    /// The public link: with the playlist's name in it when [`CollabInfo::slug`] is known.
    pub share_url: String,
    /// Listed on the owner's profile.
    pub public: bool,
    pub role: CollabRole,
    pub contributors: Vec<CollabContributor>,
}

/// Events emitted by the collab domain for frontend notices & clipboard actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabEvent {
    InviteReady {
        playlist_id: Uuid,
        invite_code: String,
        url: String,
    },
    /// An invite code was looked up: the frontend asks «Unirti a …?» (or, if the person is already in,
    /// just opens the playlist). Nothing has been joined.
    InvitePreviewed(InvitePreview),
    Accepted {
        playlist_id: Uuid,
        title: String,
    },
    Synced {
        playlist_id: Uuid,
    },
    /// The playlist is on the share site: `url` is its public link.
    Shared {
        playlist_id: Uuid,
        url: String,
    },
    /// The playlist is now listed on the owner's profile, or no longer is.
    VisibilityChanged {
        playlist_id: Uuid,
        public: bool,
    },
    /// A name link was looked up: the playlist it points at, to open.
    PlaylistResolved {
        handle: String,
        id: Uuid,
        /// The person's own copy of it (their playlist, or one they joined), which opens instead of the
        /// read-only view.
        local: Option<Uuid>,
    },
    Revoked {
        playlist_id: Uuid,
        handle: String,
    },
    Failed(String),
}

impl CollabEvent {
    pub fn message(&self) -> String {
        match self {
            Self::InviteReady { .. } => "Link invito collaborativo copiato".to_owned(),
            Self::InvitePreviewed(preview) => format!("Invito a «{}»", preview.title),
            Self::Accepted { title, .. } => format!("Ti sei unito alla playlist «{title}»"),
            Self::Synced { .. } => "Playlist collaborativa sincronizzata".to_owned(),
            Self::Shared { .. } => "Playlist pubblicata: il link è attivo".to_owned(),
            Self::VisibilityChanged { public: true, .. } => {
                "Playlist pubblica: si vede sul tuo profilo".to_owned()
            }
            Self::VisibilityChanged { public: false, .. } => "Playlist di nuovo privata".to_owned(),
            Self::PlaylistResolved { .. } => "Apro la playlist…".to_owned(),
            Self::Revoked { handle, .. } => format!("Collaboratore @{handle} revocato"),
            Self::Failed(msg) => msg.clone(),
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Failed(_))
    }
}

/// A [`CollabEvent`] tagged with a monotonic sequence number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabRaised {
    pub seq: u64,
    pub event: CollabEvent,
}

/// The public playlists of one person, as the share site lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfilePlaylists {
    /// As asked for.
    pub handle: String,
    pub playlists: Vec<PublicPlaylist>,
}

impl CollabView {
    /// The public link of the playlist the share site knows as `remote_id`, with its name in it when this
    /// install has seen the name (a playlist it published or joined, or the one open now), by id otherwise.
    pub fn share_url(&self, handle: &str, remote_id: Uuid) -> String {
        let slug = self
            .playlists
            .values()
            .find(|info| info.remote_playlist_id == remote_id)
            .and_then(|info| info.slug.as_deref())
            .or_else(|| match &self.opened_shared {
                Some(Load::Ready(bundle)) if bundle.playlist.id == remote_id => {
                    bundle.playlist.slug.as_deref()
                }
                _ => None,
            });
        playlist_share_link(&self.share_base_url, handle, slug, remote_id)
    }

    /// Whether [`CollabView::share_url`] would carry the playlist's name.
    pub fn has_share_name(&self, remote_id: Uuid) -> bool {
        self.playlists.values().any(|info| info.remote_playlist_id == remote_id && info.slug.is_some())
            || matches!(&self.opened_shared, Some(Load::Ready(bundle))
                if bundle.playlist.id == remote_id && bundle.playlist.slug.is_some())
    }
}

/// Frontend-visible snapshot of collaborative playlists.
#[derive(Debug, Clone, Default)]
pub struct CollabView {
    pub share_base_url: String,
    /// This install's handle while signed out (`ospite-xxxxxx`); see [`effective_handle`].
    pub guest_handle: String,
    pub playlists: HashMap<Uuid, CollabInfo>,
    pub busy: HashSet<Uuid>,
    pub opened_shared: Option<Load<Arc<CollabBundle>>>,
    /// The playlists the last profile asked for lists (see [`CollabCmd::LoadPublicPlaylists`]).
    pub profile_playlists: Option<Arc<ProfilePlaylists>>,
    /// The invite just looked up, waiting for the person's answer.
    pub invite_preview: Option<Arc<InvitePreview>>,
    pub events: VecDeque<CollabRaised>,
}

pub(crate) enum Job {
    Publish {
        client: CollabClient,
        share_base_url: String,
        playlist_id: Uuid,
        title: String,
        owner_handle: String,
        owner_name: String,
        tracks: Vec<Track>,
        existing_token: Option<String>,
        /// The last `playlist.updated_at` received: the republish's precondition.
        if_updated_at: Option<u64>,
        /// Only the public link was asked for: no invite is announced.
        share_only: bool,
        /// Lists the playlist on the profile, or takes it off; `None` leaves it as it is.
        public: Option<bool>,
    },
    SetPublic {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        handle: String,
        /// The slug, or the id when the playlist has none yet.
        reference: String,
        owner_token: String,
        public: bool,
    },
    PublicPlaylists {
        client: CollabClient,
        share_base_url: String,
        handle: String,
    },
    ResolveSlug {
        client: CollabClient,
        share_base_url: String,
        handle: String,
        slug: String,
    },
    RotateInvite {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        remote_id: Uuid,
        owner_token: String,
    },
    PreviewInvite {
        client: CollabClient,
        share_base_url: String,
        invite_code: String,
    },
    AcceptInvite {
        client: CollabClient,
        share_base_url: String,
        invite_code: String,
        handle: String,
        display_name: String,
    },
    Refresh {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        remote_id: Uuid,
        token: Option<String>,
    },
    AddTrack {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        remote_id: Uuid,
        token: String,
        track: Box<Track>,
    },
    RemoveTrack {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        remote_id: Uuid,
        token: String,
        track_id: Uuid,
    },
    Revoke {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        remote_id: Uuid,
        owner_token: String,
        handle: String,
    },
    OpenShared {
        client: CollabClient,
        share_base_url: String,
        id: Uuid,
    },
}

impl Job {
    fn name(&self) -> &'static str {
        match self {
            Self::Publish { .. } => "Publish",
            Self::RotateInvite { .. } => "RotateInvite",
            Self::PreviewInvite { .. } => "PreviewInvite",
            Self::AcceptInvite { .. } => "AcceptInvite",
            Self::Refresh { .. } => "Refresh",
            Self::AddTrack { .. } => "AddTrack",
            Self::RemoveTrack { .. } => "RemoveTrack",
            Self::Revoke { .. } => "Revoke",
            Self::OpenShared { .. } => "OpenShared",
            Self::SetPublic { .. } => "SetPublic",
            Self::PublicPlaylists { .. } => "PublicPlaylists",
            Self::ResolveSlug { .. } => "ResolveSlug",
        }
    }
}

impl fmt::Debug for Job {
    /// Jobs carry bearer tokens: only which job it is ever gets printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(self.name()).finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub(crate) enum Done {
    Published {
        local_id: Uuid,
        share_only: bool,
        public: Option<bool>,
        result: Result<Published, CollabError>,
    },
    PublicSet {
        local_id: Uuid,
        result: Result<bool, CollabError>,
    },
    PublicPlaylists {
        handle: String,
        result: Result<Vec<PublicPlaylist>, CollabError>,
    },
    SlugResolved {
        result: Result<CollabBundle, CollabError>,
    },
    Rotated {
        local_id: Uuid,
        result: Result<String, CollabError>,
    },
    Previewed {
        code: String,
        result: Result<InvitePreview, CollabError>,
    },
    Accepted {
        result: Result<CollabBundle, CollabError>,
    },
    Refreshed {
        local_id: Uuid,
        result: Result<CollabBundle, CollabError>,
    },
    TrackSynced {
        local_id: Uuid,
        result: Result<CollabBundle, CollabError>,
    },
    Revoked {
        local_id: Uuid,
        handle: String,
        result: Result<RevokeOutcome, CollabError>,
    },
    OpenedShared {
        result: Result<CollabBundle, CollabError>,
    },
}

impl Job {
    pub(crate) async fn run(self) -> Done {
        match self {
            Self::Publish {
                client,
                share_base_url,
                playlist_id,
                title,
                owner_handle,
                owner_name,
                tracks,
                existing_token,
                if_updated_at,
                share_only,
                public,
            } => {
                let result = client
                    .republish_playlist(PublishRequest {
                        share_base_url: &share_base_url,
                        playlist_id,
                        title: &title,
                        owner_handle: &owner_handle,
                        owner_name: &owner_name,
                        tracks: &tracks,
                        existing_owner_token: existing_token.as_deref(),
                        if_updated_at,
                        public,
                    })
                    .await;
                Done::Published { local_id: playlist_id, share_only, public, result }
            }
            Self::RotateInvite { client, share_base_url, local_id, remote_id, owner_token } => {
                let result = client.rotate_invite(&share_base_url, remote_id, &owner_token).await;
                Done::Rotated { local_id, result }
            }
            Self::PreviewInvite { client, share_base_url, invite_code } => {
                let result = client.preview_invite(&share_base_url, &invite_code).await;
                Done::Previewed { code: invite_code, result }
            }
            Self::AcceptInvite { client, share_base_url, invite_code, handle, display_name } => {
                let result =
                    client.accept_invite(&share_base_url, &invite_code, &handle, &display_name).await;
                Done::Accepted { result }
            }
            Self::Refresh { client, share_base_url, local_id, remote_id, token } => {
                let result = client.fetch_playlist(&share_base_url, remote_id, token.as_deref()).await;
                Done::Refreshed { local_id, result }
            }
            Self::AddTrack { client, share_base_url, local_id, remote_id, token, track } => {
                let result = client.add_track(&share_base_url, remote_id, &token, &track).await;
                Done::TrackSynced { local_id, result }
            }
            Self::RemoveTrack { client, share_base_url, local_id, remote_id, token, track_id } => {
                let result = client.remove_track(&share_base_url, remote_id, &token, track_id).await;
                Done::TrackSynced { local_id, result }
            }
            Self::Revoke { client, share_base_url, local_id, remote_id, owner_token, handle } => {
                let result =
                    client.revoke_collaborator(&share_base_url, remote_id, &owner_token, &handle).await;
                Done::Revoked { local_id, handle, result }
            }
            Self::OpenShared { client, share_base_url, id } => {
                let result = client.fetch_playlist(&share_base_url, id, None).await;
                Done::OpenedShared { result }
            }
            Self::SetPublic { client, share_base_url, local_id, handle, reference, owner_token, public } => {
                let result =
                    client.set_public(&share_base_url, &handle, &reference, &owner_token, public).await;
                Done::PublicSet { local_id, result }
            }
            Self::PublicPlaylists { client, share_base_url, handle } => {
                let result = client.fetch_public_playlists(&share_base_url, &handle).await;
                Done::PublicPlaylists { handle, result }
            }
            Self::ResolveSlug { client, share_base_url, handle, slug } => {
                let result = client.fetch_playlist_by_slug(&share_base_url, &handle, &slug).await;
                Done::SlugResolved { result }
            }
        }
    }

    pub(crate) fn lost(&self) -> Done {
        match self {
            Self::Publish { playlist_id, share_only, public, .. } => Done::Published {
                local_id: *playlist_id,
                share_only: *share_only,
                public: *public,
                result: Err(CollabError::Unavailable),
            },
            Self::SetPublic { local_id, .. } => {
                Done::PublicSet { local_id: *local_id, result: Err(CollabError::Unavailable) }
            }
            Self::PublicPlaylists { handle, .. } => {
                Done::PublicPlaylists { handle: handle.clone(), result: Err(CollabError::Unavailable) }
            }
            Self::ResolveSlug { .. } => Done::SlugResolved { result: Err(CollabError::Unavailable) },
            Self::RotateInvite { local_id, .. } => {
                Done::Rotated { local_id: *local_id, result: Err(CollabError::Unavailable) }
            }
            Self::PreviewInvite { invite_code, .. } => {
                Done::Previewed { code: invite_code.clone(), result: Err(CollabError::Unavailable) }
            }
            Self::AcceptInvite { .. } => Done::Accepted { result: Err(CollabError::Unavailable) },
            Self::Refresh { local_id, .. } => {
                Done::Refreshed { local_id: *local_id, result: Err(CollabError::Unavailable) }
            }
            Self::AddTrack { local_id, .. } | Self::RemoveTrack { local_id, .. } => {
                Done::TrackSynced { local_id: *local_id, result: Err(CollabError::Unavailable) }
            }
            Self::Revoke { local_id, handle, .. } => Done::Revoked {
                local_id: *local_id,
                handle: handle.clone(),
                result: Err(CollabError::Unavailable),
            },
            Self::OpenShared { .. } => Done::OpenedShared { result: Err(CollabError::Unavailable) },
        }
    }
}

pub(crate) struct CollabContext<'a> {
    pub playlists: &'a [Playlist],
    pub handle: Option<&'a str>,
    pub display_name: Option<&'a str>,
}

/// The newest copy of a playlist that arrived while the person's own edits were still on their way.
#[derive(Debug)]
struct Deferred {
    name: String,
    tracks: Vec<Track>,
    updated_at: u64,
}

#[derive(Debug)]
pub(crate) struct Collab {
    pub(crate) view: Arc<CollabView>,
    client: CollabClient,
    store: CollabStore,
    store_path: Option<PathBuf>,
    share_base_url: String,
    library_cmds: Vec<LibraryCmd>,
    seq: u64,
    /// Per playlist, the additions and removals sent to the Worker that have not answered yet.
    inflight: HashMap<Uuid, usize>,
    /// While those are on their way a copy coming from the Worker would replace the person's edits:
    /// the newest one waits here and is applied when the last answer is in.
    deferred: HashMap<Uuid, Deferred>,
    /// The invite code of the lookup the person is answering: an older lookup's answer is ignored.
    preview_code: Option<String>,
    /// What the store said when it was read: told once, at the start.
    startup_problem: Option<String>,
    /// A failed save was already told: not again until one works.
    save_told: bool,
}

impl Default for Collab {
    fn default() -> Self {
        Self::new(config::DEFAULT_SHARE_BASE_URL.to_owned(), None)
    }
}

impl Collab {
    pub(crate) fn new(share_base_url: String, store_path: Option<PathBuf>) -> Self {
        let mut store = CollabStore::load(store_path.as_deref());
        let startup_problem = store.take_problem();
        let share_base_url = config::share_base_url(&share_base_url);
        let adopted = store.adopt_host(&share_host(&share_base_url));
        let (guest_handle, made) = store.guest_handle();
        let mut domain = Self {
            view: Arc::new(CollabView {
                share_base_url: share_base_url.clone(),
                guest_handle,
                ..CollabView::default()
            }),
            client: CollabClient::new(),
            store,
            store_path,
            share_base_url,
            library_cmds: Vec::new(),
            seq: 0,
            inflight: HashMap::new(),
            deferred: HashMap::new(),
            preview_code: None,
            startup_problem,
            save_told: false,
        };
        if adopted || made {
            domain.persist();
        }
        domain.sync_view_map();
        domain
    }

    /// The core starts: what the store said while it was read is told now (an event raised before the
    /// first publication would be older than every frontend's start mark).
    pub(crate) fn start(&mut self) {
        if let Some(problem) = self.startup_problem.take() {
            self.raise(CollabEvent::Failed(problem));
        }
    }

    pub(crate) fn set_share_base(&mut self, configured: &str) {
        let next = config::share_base_url(configured);
        if next != self.share_base_url {
            self.share_base_url = next.clone();
            Arc::make_mut(&mut self.view).share_base_url = next;
            self.sync_view_map();
        }
    }

    pub(crate) fn has_binding(&self, playlist_id: Uuid) -> bool {
        self.store.get(playlist_id).is_some()
    }

    pub(crate) fn take_library(&mut self) -> Vec<LibraryCmd> {
        std::mem::take(&mut self.library_cmds)
    }

    /// The binding of `local_id` and the base URL to talk to, if the share site in use is the one that
    /// issued the token: it is never sent to another host.
    /// Puts the playlist on the share site and gives it a name for its link: the first publish, or for an owner's
    /// playlist from before names an update that assigns one. A playlist that already has a name, and a joined
    /// one, have nothing to do.
    fn share(
        &mut self,
        id: Uuid,
        public: Option<bool>,
        ctx: &CollabContext<'_>,
        handle: String,
        display_name: String,
        effects: &mut Vec<Effect>,
    ) {
        // The page shows «Preparo il link…» and waits for an event: every way out of here raises one.
        if self.view.busy.contains(&id) {
            self.raise(CollabEvent::Failed(BUSY_MESSAGE.into()));
            return;
        }
        let (existing_token, if_updated_at) = match self.store.get(id) {
            Some(binding) if binding.role != CollabRole::Owner || binding.slug.is_some() => {
                // Already named: a share asks only for the link, which is known.
                if public.is_none() {
                    let url = self.share_url_of(id);
                    self.raise(CollabEvent::Shared { playlist_id: id, url });
                }
                return;
            }
            Some(_) => {
                let Some((binding, _)) = self.bound(id) else { return };
                (Some(binding.auth_token), Some(binding.updated_at).filter(|at| *at > 0))
            }
            None => (None, None),
        };
        let Some(playlist) = ctx.playlists.iter().find(|p| p.id == id) else {
            self.raise(CollabEvent::Failed("Playlist non trovata.".into()));
            return;
        };
        Arc::make_mut(&mut self.view).busy.insert(id);
        effects.push(Effect::Run(effect::Job::Collab(Job::Publish {
            client: self.client.clone(),
            share_base_url: self.share_base_url.clone(),
            playlist_id: id,
            title: playlist.name.clone(),
            owner_handle: handle,
            owner_name: display_name,
            tracks: playlist.tracks.clone(),
            existing_token,
            if_updated_at,
            share_only: true,
            public,
        })));
    }

    fn bound(&mut self, local_id: Uuid) -> Option<(CollabBinding, String)> {
        let binding = self.store.get(local_id).cloned()?;
        if binding.share_host != share_host(&self.share_base_url) {
            self.raise(CollabEvent::Failed(format!(
                "Questa playlist collaborativa appartiene a {}: non invio il tuo accesso a un altro sito di condivisione.",
                binding.share_host
            )));
            return None;
        }
        Some((binding, self.share_base_url.clone()))
    }

    pub(crate) fn sync_track_added(&mut self, local_id: Uuid, track: Track, effects: &mut Vec<Effect>) {
        let Some((binding, share_base_url)) = self.bound(local_id) else { return };
        *self.inflight.entry(local_id).or_insert(0) += 1;
        effects.push(Effect::Run(effect::Job::Collab(Job::AddTrack {
            client: self.client.clone(),
            share_base_url,
            local_id,
            remote_id: binding.remote_playlist_id,
            token: binding.auth_token,
            track: Box::new(track),
        })));
    }

    pub(crate) fn sync_track_removed(&mut self, local_id: Uuid, track_id: Uuid, effects: &mut Vec<Effect>) {
        let Some((binding, share_base_url)) = self.bound(local_id) else { return };
        *self.inflight.entry(local_id).or_insert(0) += 1;
        effects.push(Effect::Run(effect::Job::Collab(Job::RemoveTrack {
            client: self.client.clone(),
            share_base_url,
            local_id,
            remote_id: binding.remote_playlist_id,
            token: binding.auth_token,
            track_id,
        })));
    }

    pub(crate) fn apply(
        &mut self,
        command: CollabCmd,
        ctx: CollabContext<'_>,
        _now: Instant,
        effects: &mut Vec<Effect>,
    ) {
        let handle = effective_handle(ctx.handle, &self.view.guest_handle);
        let display_name = ctx.display_name.filter(|s| !s.trim().is_empty()).unwrap_or(&handle).to_owned();
        match command {
            CollabCmd::CreateInvite { id } => {
                let Some(playlist) = ctx.playlists.iter().find(|p| p.id == id) else {
                    self.raise(CollabEvent::Failed("Playlist non trovata.".into()));
                    return;
                };
                if let Some(binding) = self.store.get(id)
                    && binding.role == CollabRole::Collaborator
                {
                    if let Some(code) = &binding.invite_code {
                        let url = collab_invite_url(&self.share_base_url, code);
                        self.raise(CollabEvent::InviteReady {
                            playlist_id: id,
                            invite_code: code.clone(),
                            url,
                        });
                    } else {
                        self.raise(CollabEvent::Failed(
                            "Solo il proprietario può generare un nuovo invito.".into(),
                        ));
                    }
                    return;
                }
                // Already published by this owner: hand out the stored link without a network
                // round trip, and without overwriting tracks collaborators added meanwhile.
                if let Some(binding) = self.store.get(id)
                    && let Some(code) = &binding.invite_code
                {
                    let url = collab_invite_url(&self.share_base_url, code);
                    self.raise(CollabEvent::InviteReady { playlist_id: id, invite_code: code.clone(), url });
                    return;
                }
                let (existing_token, if_updated_at) = match self.store.get(id) {
                    Some(_) => {
                        let Some((binding, _)) = self.bound(id) else { return };
                        (Some(binding.auth_token), Some(binding.updated_at).filter(|at| *at > 0))
                    }
                    None => (None, None),
                };
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::Publish {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    playlist_id: id,
                    title: playlist.name.clone(),
                    owner_handle: handle,
                    owner_name: display_name,
                    tracks: playlist.tracks.clone(),
                    existing_token,
                    if_updated_at,
                    share_only: false,
                    public: None,
                })));
            }
            CollabCmd::Share { id } => self.share(id, None, &ctx, handle, display_name, effects),
            CollabCmd::SetPublic { id, public } => {
                if let Some(binding) = self.store.get(id)
                    && binding.role != CollabRole::Owner
                {
                    self.raise(CollabEvent::Failed(
                        "Solo il proprietario può cambiare la visibilità della playlist.".into(),
                    ));
                    return;
                }
                let bound_with_name = self.store.get(id).is_some_and(|b| b.slug.is_some());
                if self.store.get(id).is_some() && bound_with_name {
                    if self.view.busy.contains(&id) {
                        self.raise(CollabEvent::Failed(BUSY_MESSAGE.into()));
                        return;
                    }
                    let Some((binding, share_base_url)) = self.bound(id) else { return };
                    Arc::make_mut(&mut self.view).busy.insert(id);
                    effects.push(Effect::Run(effect::Job::Collab(Job::SetPublic {
                        client: self.client.clone(),
                        share_base_url,
                        local_id: id,
                        handle: binding.owner_handle.clone(),
                        reference: binding
                            .slug
                            .clone()
                            .unwrap_or_else(|| binding.remote_playlist_id.to_string()),
                        owner_token: binding.auth_token,
                        public,
                    })));
                } else {
                    // Not on the share site yet, or from before names: a publish carries the flag and gives
                    // the playlist its name.
                    self.share(id, Some(public), &ctx, handle, display_name, effects);
                }
            }
            CollabCmd::LoadPublicPlaylists { handle } => {
                let handle = handle.trim().to_owned();
                if !is_valid_handle(&handle) {
                    return;
                }
                effects.push(Effect::Run(effect::Job::Collab(Job::PublicPlaylists {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    handle,
                })));
            }
            CollabCmd::ResolveSlug { handle, slug } => {
                let (handle, slug) = (handle.trim().to_owned(), slug.trim().to_owned());
                if !is_valid_handle(&handle) || !is_valid_slug(&slug) {
                    self.raise(CollabEvent::Failed("Link playlist non valido.".into()));
                    return;
                }
                effects.push(Effect::Run(effect::Job::Collab(Job::ResolveSlug {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    handle,
                    slug,
                })));
            }
            CollabCmd::RotateInvite { id } => {
                if self.store.get(id).is_none() {
                    self.apply(CollabCmd::CreateInvite { id }, ctx, _now, effects);
                    return;
                }
                let Some((binding, share_base_url)) = self.bound(id) else { return };
                if binding.role != CollabRole::Owner {
                    self.raise(CollabEvent::Failed(
                        "Solo il proprietario può rigenerare il link di invito.".into(),
                    ));
                    return;
                }
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::RotateInvite {
                    client: self.client.clone(),
                    share_base_url,
                    local_id: id,
                    remote_id: binding.remote_playlist_id,
                    owner_token: binding.auth_token,
                })));
            }
            CollabCmd::PreviewInvite { code } => {
                let code = code.trim().to_owned();
                if !valid_code(&code) {
                    self.raise(CollabEvent::Failed("Codice invito non valido.".into()));
                    return;
                }
                self.preview_code = Some(code.clone());
                Arc::make_mut(&mut self.view).invite_preview = None;
                effects.push(Effect::Run(effect::Job::Collab(Job::PreviewInvite {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    invite_code: code,
                })));
            }
            CollabCmd::DismissInvite => {
                self.preview_code = None;
                if self.view.invite_preview.is_some() {
                    Arc::make_mut(&mut self.view).invite_preview = None;
                }
            }
            CollabCmd::AcceptInvite { code } => {
                let code = code.trim().to_owned();
                if !valid_code(&code) {
                    self.raise(CollabEvent::Failed("Codice invito mancante o non valido.".into()));
                    return;
                }
                self.preview_code = None;
                if self.view.invite_preview.is_some() {
                    Arc::make_mut(&mut self.view).invite_preview = None;
                }
                effects.push(Effect::Run(effect::Job::Collab(Job::AcceptInvite {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    invite_code: code,
                    handle,
                    display_name,
                })));
            }
            CollabCmd::Refresh(id) => {
                let Some((binding, share_base_url)) = self.bound(id) else { return };
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::Refresh {
                    client: self.client.clone(),
                    share_base_url,
                    local_id: id,
                    remote_id: binding.remote_playlist_id,
                    token: (binding.role == CollabRole::Owner).then(|| binding.auth_token.clone()),
                })));
            }
            CollabCmd::RevokeCollaborator { id, handle } => {
                if self.store.get(id).is_none() {
                    return;
                }
                let Some((binding, share_base_url)) = self.bound(id) else { return };
                if binding.role != CollabRole::Owner {
                    self.raise(CollabEvent::Failed(
                        "Solo il proprietario può rimuovere i collaboratori.".into(),
                    ));
                    return;
                }
                if !is_valid_handle(handle.trim()) {
                    self.raise(CollabEvent::Failed("Nome utente non valido.".into()));
                    return;
                }
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::Revoke {
                    client: self.client.clone(),
                    share_base_url,
                    local_id: id,
                    remote_id: binding.remote_playlist_id,
                    owner_token: binding.auth_token,
                    handle,
                })));
            }
            CollabCmd::OpenShared { handle: _, id } => {
                Arc::make_mut(&mut self.view).opened_shared = Some(Load::Loading);
                effects.push(Effect::Run(effect::Job::Collab(Job::OpenShared {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    id,
                })));
            }
        }
    }

    /// `library` is the person's playlists as they are now (a joined playlist needs room in them).
    pub(crate) fn done(
        &mut self,
        done: Done,
        library: &[Playlist],
        _now: Instant,
        _effects: &mut Vec<Effect>,
    ) {
        match done {
            Done::Published { local_id, share_only, public, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(published) => self.published(local_id, share_only, public, published),
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            Done::PublicSet { local_id, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(public) => {
                        if let Some(mut binding) = self.store.get(local_id).cloned() {
                            binding.public = public;
                            self.store.insert(binding);
                            self.persist();
                            self.sync_view_map();
                        }
                        self.raise(CollabEvent::VisibilityChanged { playlist_id: local_id, public });
                    }
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            // A profile whose list could not be read just shows none: the person did nothing to be told about.
            Done::PublicPlaylists { handle, result } => {
                if let Ok(playlists) = result {
                    Arc::make_mut(&mut self.view).profile_playlists =
                        Some(Arc::new(ProfilePlaylists { handle, playlists }));
                }
            }
            Done::SlugResolved { result } => match result {
                Ok(bundle) => {
                    let local = self.store.find_by_remote(bundle.playlist.id).map(|b| b.local_playlist_id);
                    self.raise(CollabEvent::PlaylistResolved {
                        handle: bundle.playlist.owner_handle,
                        id: bundle.playlist.id,
                        local,
                    });
                }
                Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
            },
            Done::Rotated { local_id, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(invite_code) => {
                        if let Some(mut binding) = self.store.get(local_id).cloned() {
                            binding.invite_code = Some(invite_code.clone());
                            self.store.insert(binding);
                            self.persist();
                            self.sync_view_map();
                        }
                        let url = collab_invite_url(&self.share_base_url, &invite_code);
                        self.raise(CollabEvent::InviteReady { playlist_id: local_id, invite_code, url });
                    }
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            Done::Previewed { code, result } => {
                if self.preview_code.as_deref() != Some(code.as_str()) {
                    return;
                }
                match result {
                    Ok(mut preview) => {
                        preview.joined_as =
                            self.store.find_by_remote(preview.playlist_id).map(|b| b.local_playlist_id);
                        Arc::make_mut(&mut self.view).invite_preview = Some(Arc::new(preview.clone()));
                        self.raise(CollabEvent::InvitePreviewed(preview));
                    }
                    Err(err) => {
                        self.preview_code = None;
                        self.raise(CollabEvent::Failed(err.to_string()));
                    }
                }
            }
            Done::Accepted { result } => match result {
                Ok(bundle) => self.accepted(bundle, library),
                Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
            },
            Done::Refreshed { local_id, result } => self.synced(local_id, result, false),
            Done::TrackSynced { local_id, result } => self.synced(local_id, result, true),
            Done::Revoked { local_id, handle, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(outcome) => {
                        if let Some(mut binding) = self.store.get(local_id).cloned() {
                            if outcome.contributors.is_empty() {
                                binding.contributors.retain(|c| !c.handle.eq_ignore_ascii_case(&handle));
                            } else {
                                binding.contributors = outcome.contributors;
                            }
                            // The old link is dead: the Worker made a new code.
                            if let Some(code) = outcome.invite_code.filter(|c| !c.is_empty()) {
                                binding.invite_code = Some(code);
                            }
                            if let Some(at) = outcome.updated_at {
                                binding.updated_at = binding.updated_at.max(at);
                            }
                            self.store.insert(binding);
                            self.persist();
                            self.sync_view_map();
                        }
                        self.raise(CollabEvent::Revoked { playlist_id: local_id, handle });
                    }
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            Done::OpenedShared { result } => {
                let next = match result {
                    Ok(bundle) => Load::Ready(Arc::new(bundle)),
                    Err(err) => {
                        self.raise(CollabEvent::Failed(err.to_string()));
                        Load::Failed(crate::error::AppError::Api {
                            status: 503,
                            code: "collab".into(),
                            message: err.to_string(),
                        })
                    }
                };
                Arc::make_mut(&mut self.view).opened_shared = Some(next);
            }
        }
    }

    /// A publish (first or republish) came back.
    fn published(&mut self, local_id: Uuid, share_only: bool, public: Option<bool>, published: Published) {
        let Published { bundle, merged } = published;
        let existing = self.store.get(local_id).cloned();
        let Some(token) =
            bundle.auth_token.clone().or_else(|| existing.as_ref().map(|b| b.auth_token.clone()))
        else {
            self.raise(CollabEvent::Failed("Token collaborativo mancante.".into()));
            return;
        };
        let invite_code = bundle
            .playlist
            .invite_code
            .clone()
            .filter(|code| !code.is_empty())
            .or_else(|| existing.and_then(|b| b.invite_code));
        let binding = CollabBinding {
            local_playlist_id: local_id,
            remote_playlist_id: bundle.playlist.id,
            owner_handle: bundle.playlist.owner_handle.clone(),
            invite_code: invite_code.clone(),
            role: bundle.role.unwrap_or(CollabRole::Owner),
            auth_token: token,
            contributors: bundle.contributors.clone(),
            share_host: share_host(&self.share_base_url),
            updated_at: bundle.playlist.updated_at,
            slug: bundle.playlist.slug.clone().filter(|slug| is_valid_slug(slug)),
            public: bundle.playlist.public,
        };
        // The binding is kept even when the invite is missing: the owner's token must not be lost.
        self.store.insert(binding);
        self.persist();
        self.sync_view_map();
        if let Some(tracks) = merged {
            // The playlist had changed on the Worker: the list that went up holds the collaborators' tracks.
            self.apply_copy(local_id, bundle.playlist.title.clone(), tracks, bundle.playlist.updated_at);
        }
        if share_only {
            if public.is_some() {
                self.raise(CollabEvent::VisibilityChanged {
                    playlist_id: local_id,
                    public: bundle.playlist.public,
                });
            } else {
                let url = self.share_url_of(local_id);
                self.raise(CollabEvent::Shared { playlist_id: local_id, url });
            }
            return;
        }
        match invite_code {
            Some(invite_code) => {
                let url = collab_invite_url(&self.share_base_url, &invite_code);
                self.raise(CollabEvent::InviteReady { playlist_id: local_id, invite_code, url });
            }
            None => self.raise(CollabEvent::Failed(
                "Il servizio di condivisione non ha restituito il codice di invito. Riprova.".into(),
            )),
        }
    }

    /// An invite was accepted (the person confirmed): the binding and the local playlist are made.
    fn accepted(&mut self, bundle: CollabBundle, library: &[Playlist]) {
        let local_id =
            self.store.find_by_remote(bundle.playlist.id).map_or(bundle.playlist.id, |b| b.local_playlist_id);
        // No room for a new playlist: the binding is not kept, it would point at nothing.
        if !library.iter().any(|p| p.id == local_id) && library.len() >= MAX_PLAYLISTS {
            self.raise(CollabEvent::Failed(format!(
                "Hai già {MAX_PLAYLISTS} playlist: eliminane una e apri di nuovo il link di invito."
            )));
            return;
        }
        let Some(token) = bundle.auth_token.clone() else {
            self.raise(CollabEvent::Failed("Token collaboratore mancante.".into()));
            return;
        };
        let binding = CollabBinding {
            local_playlist_id: local_id,
            remote_playlist_id: bundle.playlist.id,
            owner_handle: bundle.playlist.owner_handle.clone(),
            invite_code: bundle.playlist.invite_code.clone(),
            role: bundle.role.unwrap_or(CollabRole::Collaborator),
            auth_token: token,
            contributors: bundle.contributors.clone(),
            share_host: share_host(&self.share_base_url),
            updated_at: bundle.playlist.updated_at,
            slug: bundle.playlist.slug.clone().filter(|slug| is_valid_slug(slug)),
            public: bundle.playlist.public,
        };
        self.store.insert(binding);
        self.persist();
        self.sync_view_map();
        let tracks: Vec<Track> = bundle.tracks.into_iter().map(Track::from).collect();
        let title = bundle.playlist.title.clone();
        self.library_cmds.push(LibraryCmd::SyncCollabPlaylist { id: local_id, name: title.clone(), tracks });
        self.raise(CollabEvent::Accepted { playlist_id: local_id, title });
    }

    /// A refresh or the answer to an addition or removal. `from_edit`: it answers one of the person's edits.
    fn synced(&mut self, local_id: Uuid, result: Result<CollabBundle, CollabError>, from_edit: bool) {
        Arc::make_mut(&mut self.view).busy.remove(&local_id);
        if from_edit && let Some(count) = self.inflight.get_mut(&local_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.inflight.remove(&local_id);
            }
        }
        match result {
            Ok(bundle) => {
                if let Some(mut binding) = self.store.get(local_id).cloned() {
                    binding.contributors = bundle.contributors.clone();
                    // The Worker only returns the code to the owner: a reply without it
                    // never erases the one already known.
                    if let Some(code) = bundle.playlist.invite_code.clone() {
                        binding.invite_code = Some(code);
                    }
                    if bundle.playlist.updated_at > 0 {
                        binding.updated_at = bundle.playlist.updated_at;
                    }
                    // A Worker from before names does not send them: what is known is kept.
                    if let Some(slug) = bundle.playlist.slug.clone().filter(|slug| is_valid_slug(slug)) {
                        binding.slug = Some(slug);
                        binding.public = bundle.playlist.public;
                    }
                    self.store.insert(binding);
                    self.persist();
                    self.sync_view_map();
                }
                let tracks: Vec<Track> = bundle.tracks.into_iter().map(Track::from).collect();
                if self.apply_copy(local_id, bundle.playlist.title, tracks, bundle.playlist.updated_at) {
                    self.raise(CollabEvent::Synced { playlist_id: local_id });
                }
            }
            // Only the Worker's own word that a collaborator was revoked ends the binding. An owner's
            // token, or any other refusal (a firewall, a missing token), keeps it.
            Err(CollabError::Revoked)
                if self.store.get(local_id).is_some_and(|b| b.role == CollabRole::Collaborator) =>
            {
                self.store.remove(local_id);
                self.inflight.remove(&local_id);
                self.deferred.remove(&local_id);
                self.persist();
                self.sync_view_map();
                self.raise(CollabEvent::Failed(CollabError::Revoked.to_string()));
            }
            Err(err) => {
                self.raise(CollabEvent::Failed(format!(
                    "Sincronizzazione della playlist collaborativa non riuscita: {err}"
                )));
                // The edits are all answered: the newest copy that waited can come in now.
                self.flush_deferred(local_id);
            }
        }
    }

    /// Applies a copy of the playlist from the Worker to the library, unless the person's own edits to it
    /// are still on their way: then it waits (the newest one) and `true` means it was applied now.
    fn apply_copy(&mut self, local_id: Uuid, name: String, tracks: Vec<Track>, updated_at: u64) -> bool {
        if self.inflight.get(&local_id).copied().unwrap_or(0) > 0 {
            let newer = self.deferred.get(&local_id).is_none_or(|waiting| updated_at >= waiting.updated_at);
            if newer {
                self.deferred.insert(local_id, Deferred { name, tracks, updated_at });
            }
            return false;
        }
        // A copy that waited and is newer than this one wins.
        let (name, tracks) = match self.deferred.remove(&local_id) {
            Some(waiting) if waiting.updated_at > updated_at => (waiting.name, waiting.tracks),
            _ => (name, tracks),
        };
        self.library_cmds.push(LibraryCmd::SyncCollabPlaylist { id: local_id, name, tracks });
        true
    }

    /// The last answer is in: the copy that waited is applied.
    fn flush_deferred(&mut self, local_id: Uuid) {
        if self.inflight.get(&local_id).copied().unwrap_or(0) > 0 {
            return;
        }
        if let Some(waiting) = self.deferred.remove(&local_id) {
            self.library_cmds.push(LibraryCmd::SyncCollabPlaylist {
                id: local_id,
                name: waiting.name,
                tracks: waiting.tracks,
            });
            self.raise(CollabEvent::Synced { playlist_id: local_id });
        }
    }

    /// Writes `collab.json`; a failure is told once, not at every write.
    fn persist(&mut self) {
        match self.store.save(self.store_path.as_deref()) {
            Ok(()) => self.save_told = false,
            Err(err) if !self.save_told => {
                self.save_told = true;
                self.raise(CollabEvent::Failed(format!(
                    "Non riesco a salvare i dati delle playlist collaborative: {err}"
                )));
            }
            Err(_) => {}
        }
    }

    /// The public link of a playlist this install has bound (by id if there is no binding).
    fn share_url_of(&self, local_id: Uuid) -> String {
        self.view.playlists.get(&local_id).map_or_else(
            || playlist_share_link(&self.share_base_url, &self.view.guest_handle, None, local_id),
            |info| info.share_url.clone(),
        )
    }

    fn sync_view_map(&mut self) {
        let mut map = HashMap::new();
        for binding in self.store.values() {
            let invite_url =
                binding.invite_code.as_deref().map(|code| collab_invite_url(&self.share_base_url, code));
            let share_url = playlist_share_link(
                &self.share_base_url,
                &binding.owner_handle,
                binding.slug.as_deref(),
                binding.remote_playlist_id,
            );
            map.insert(
                binding.local_playlist_id,
                CollabInfo {
                    local_playlist_id: binding.local_playlist_id,
                    remote_playlist_id: binding.remote_playlist_id,
                    owner_handle: binding.owner_handle.clone(),
                    invite_code: binding.invite_code.clone(),
                    invite_url,
                    slug: binding.slug.clone(),
                    share_url,
                    public: binding.public,
                    role: binding.role,
                    contributors: binding.contributors.clone(),
                },
            );
        }
        Arc::make_mut(&mut self.view).playlists = map;
    }

    fn raise(&mut self, event: CollabEvent) {
        self.seq += 1;
        let events = &mut Arc::make_mut(&mut self.view).events;
        events.push_back(CollabRaised { seq: self.seq, event });
        while events.len() > EVENTS {
            events.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::fixtures::track;
    use crate::collab::{CollabPlaylistMeta, CollabTrack};

    fn playlist(id: u128, tracks: Vec<Track>) -> Playlist {
        Playlist {
            id: Uuid::from_u128(id),
            name: format!("Playlist {id}"),
            tracks,
            pending: Vec::new(),
            public: false,
            cover: None,
        }
    }

    fn bundle(remote: u128, updated_at: u64, tracks: &[Track], token: Option<&str>) -> CollabBundle {
        CollabBundle {
            playlist: CollabPlaylistMeta {
                id: Uuid::from_u128(remote),
                title: "Notte".into(),
                owner_handle: "mario".into(),
                owner_name: "Mario".into(),
                cover_url: None,
                invite_code: None,
                slug: None,
                public: false,
                created_at: 1,
                updated_at,
            },
            contributors: Vec::new(),
            tracks: tracks.iter().map(CollabTrack::from).collect(),
            role: None,
            auth_token: token.map(str::to_owned),
        }
    }

    fn collaborator(local: u128, remote: u128, role: CollabRole) -> CollabBinding {
        CollabBinding {
            local_playlist_id: Uuid::from_u128(local),
            remote_playlist_id: Uuid::from_u128(remote),
            owner_handle: "mario".into(),
            invite_code: None,
            role,
            auth_token: "secret-token".into(),
            contributors: Vec::new(),
            share_host: share_host(config::DEFAULT_SHARE_BASE_URL),
            updated_at: 5,
            slug: None,
            public: false,
        }
    }

    fn with_binding(binding: CollabBinding) -> Collab {
        let mut domain = Collab::default();
        domain.store.insert(binding);
        domain.sync_view_map();
        domain
    }

    fn ctx(playlists: &[Playlist]) -> CollabContext<'_> {
        CollabContext { playlists, handle: None, display_name: None }
    }

    fn jobs(effects: &[Effect]) -> Vec<&Job> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Run(effect::Job::Collab(job)) => Some(job),
                _ => None,
            })
            .collect()
    }

    fn last_event(domain: &Collab) -> Option<&CollabEvent> {
        domain.view.events.back().map(|raised| &raised.event)
    }

    fn done(domain: &mut Collab, done: Done, library: &[Playlist]) {
        domain.done(done, library, Instant::now(), &mut Vec::new());
    }

    #[test]
    fn a_preview_looks_the_invite_up_and_only_the_confirmation_joins() {
        let mut domain = Collab::default();
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::PreviewInvite { code: " INVITE42 ".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        let [Job::PreviewInvite { invite_code, .. }] = &jobs(&effects)[..] else { panic!("{effects:?}") };
        assert_eq!(invite_code, "INVITE42");
        assert!(domain.store.values().next().is_none(), "nothing joined");

        let preview = InvitePreview {
            code: "INVITE42".into(),
            playlist_id: Uuid::from_u128(9),
            title: "Notte".into(),
            owner_handle: "mario".into(),
            owner_name: "Mario".into(),
            track_count: 3,
            cover_url: None,
            joined_as: None,
        };
        done(&mut domain, Done::Previewed { code: "OTHER99".into(), result: Ok(preview.clone()) }, &[]);
        assert!(domain.view.invite_preview.is_none(), "an old lookup's answer is ignored");
        done(&mut domain, Done::Previewed { code: "INVITE42".into(), result: Ok(preview.clone()) }, &[]);
        assert_eq!(domain.view.invite_preview.as_deref(), Some(&preview));
        assert!(matches!(last_event(&domain), Some(CollabEvent::InvitePreviewed(p)) if p.track_count == 3));
        assert!(domain.store.values().next().is_none(), "still nothing joined");

        // The person said yes: only now a job that joins is made.
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::AcceptInvite { code: "INVITE42".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        assert!(matches!(&jobs(&effects)[..], [Job::AcceptInvite { .. }]));
        assert!(domain.view.invite_preview.is_none());
    }

    #[test]
    fn a_failed_or_dismissed_preview_leaves_nothing_behind() {
        let mut domain = Collab::default();
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::PreviewInvite { code: "bad code!".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        assert!(effects.is_empty());
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(_))));
        domain.apply(
            CollabCmd::PreviewInvite { code: "INVITE42".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        done(
            &mut domain,
            Done::Previewed {
                code: "INVITE42".into(),
                result: Err(CollabError::Rejected("Invito non trovato.".into())),
            },
            &[],
        );
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(m)) if m == "Invito non trovato."));
        assert!(domain.view.invite_preview.is_none());
    }

    #[test]
    fn a_preview_of_a_playlist_already_joined_says_which_one() {
        let mut domain = with_binding(collaborator(1, 9, CollabRole::Collaborator));
        domain.apply(
            CollabCmd::PreviewInvite { code: "INVITE42".into() },
            ctx(&[]),
            Instant::now(),
            &mut Vec::new(),
        );
        let preview = InvitePreview {
            code: "INVITE42".into(),
            playlist_id: Uuid::from_u128(9),
            title: "Notte".into(),
            owner_handle: "mario".into(),
            owner_name: "Mario".into(),
            track_count: 0,
            cover_url: None,
            joined_as: None,
        };
        done(&mut domain, Done::Previewed { code: "INVITE42".into(), result: Ok(preview) }, &[]);
        assert_eq!(domain.view.invite_preview.as_ref().and_then(|p| p.joined_as), Some(Uuid::from_u128(1)));
    }

    #[test]
    fn a_signed_out_publish_uses_the_install_guest_handle_and_the_republish_its_precondition() {
        let mut domain = Collab::default();
        let list = [playlist(1, vec![track(1)])];
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::CreateInvite { id: Uuid::from_u128(1) },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        let [Job::Publish { owner_handle, if_updated_at, existing_token, .. }] = &jobs(&effects)[..] else {
            panic!("{effects:?}")
        };
        assert_eq!(owner_handle, &domain.view.guest_handle);
        assert!(owner_handle.starts_with("ospite-"));
        assert_eq!((existing_token, if_updated_at), (&None, &None));

        // Owned but without a known invite: the republish carries the last `updated_at`.
        let mut domain = with_binding(collaborator(1, 1, CollabRole::Owner));
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::CreateInvite { id: Uuid::from_u128(1) },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        let [Job::Publish { if_updated_at, existing_token, .. }] = &jobs(&effects)[..] else {
            panic!("{effects:?}")
        };
        assert_eq!((existing_token.as_deref(), *if_updated_at), (Some("secret-token"), Some(5)));
    }

    #[test]
    fn a_publish_without_an_invite_code_is_an_error_but_keeps_the_owner_token() {
        let mut domain = Collab::default();
        let reply = || Ok(Published { bundle: bundle(1, 3, &[track(1)], Some("owner-token")), merged: None });
        done(
            &mut domain,
            Done::Published {
                local_id: Uuid::from_u128(1),
                share_only: false,
                public: None,
                result: reply(),
            },
            &[],
        );
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(_))));
        let kept = domain.store.get(Uuid::from_u128(1)).unwrap();
        assert_eq!((kept.auth_token.as_str(), kept.updated_at), ("owner-token", 3));
        // The public link alone needs no invite.
        let mut domain = Collab::default();
        done(
            &mut domain,
            Done::Published { local_id: Uuid::from_u128(1), share_only: true, public: None, result: reply() },
            &[],
        );
        assert!(matches!(last_event(&domain), Some(CollabEvent::Shared { .. })));
        // With a code it is announced.
        let mut with_code = bundle(1, 3, &[], Some("owner-token"));
        with_code.playlist.invite_code = Some("ABCD1234".into());
        done(
            &mut domain,
            Done::Published {
                local_id: Uuid::from_u128(2),
                share_only: false,
                public: None,
                result: Ok(Published { bundle: with_code, merged: None }),
            },
            &[],
        );
        assert!(
            matches!(last_event(&domain), Some(CollabEvent::InviteReady { invite_code, .. }) if invite_code == "ABCD1234")
        );
    }

    #[test]
    fn a_merged_republish_brings_the_collaborators_tracks_into_the_library() {
        let mut domain = Collab::default();
        let mut reply = bundle(1, 9, &[], Some("owner-token"));
        reply.playlist.invite_code = Some("ABCD1234".into());
        let merged = vec![track(2), track(1)];
        done(
            &mut domain,
            Done::Published {
                local_id: Uuid::from_u128(1),
                share_only: false,
                public: None,
                result: Ok(Published { bundle: reply, merged: Some(merged.clone()) }),
            },
            &[],
        );
        let [LibraryCmd::SyncCollabPlaylist { id, tracks, .. }] = &domain.take_library()[..] else {
            panic!("expected one sync")
        };
        assert_eq!((*id, tracks.len()), (Uuid::from_u128(1), 2));
    }

    #[test]
    fn only_a_revoked_collaborator_loses_the_binding() {
        let local = Uuid::from_u128(1);
        // The owner's token survives even the Worker's own «revoked» (and a firewall's 403).
        for err in [CollabError::Revoked, CollabError::Blocked, CollabError::Unavailable] {
            let mut owner = with_binding(collaborator(1, 1, CollabRole::Owner));
            done(&mut owner, Done::Refreshed { local_id: local, result: Err(err) }, &[]);
            assert!(owner.has_binding(local));
            assert!(matches!(last_event(&owner), Some(CollabEvent::Failed(_))));
        }
        // A collaborator keeps it through a firewall page or an outage ...
        for err in [CollabError::Blocked, CollabError::Unavailable, CollabError::Rejected("x".into())] {
            let mut member = with_binding(collaborator(1, 9, CollabRole::Collaborator));
            done(&mut member, Done::TrackSynced { local_id: local, result: Err(err) }, &[]);
            assert!(member.has_binding(local));
        }
        // ... and loses it only when the Worker says the access was revoked.
        let mut member = with_binding(collaborator(1, 9, CollabRole::Collaborator));
        done(&mut member, Done::Refreshed { local_id: local, result: Err(CollabError::Revoked) }, &[]);
        assert!(!member.has_binding(local));
        assert!(member.view.playlists.is_empty());
        assert!(matches!(last_event(&member), Some(CollabEvent::Failed(m)) if m.contains("revocato")));
    }

    #[test]
    fn a_sync_failure_is_told_with_its_reason() {
        let mut member = with_binding(collaborator(1, 9, CollabRole::Collaborator));
        done(
            &mut member,
            Done::Refreshed { local_id: Uuid::from_u128(1), result: Err(CollabError::Unavailable) },
            &[],
        );
        assert!(matches!(last_event(&member), Some(CollabEvent::Failed(m)) if m.contains("non riuscita")));
    }

    #[test]
    fn a_copy_from_the_worker_waits_while_local_edits_are_on_their_way() {
        let local = Uuid::from_u128(1);
        let mut domain = with_binding(collaborator(1, 9, CollabRole::Collaborator));
        let mut effects = Vec::new();
        domain.sync_track_added(local, track(2), &mut effects);
        domain.sync_track_added(local, track(3), &mut effects);
        assert_eq!(jobs(&effects).len(), 2);

        // A refresh arrives while both are in flight: it is not applied.
        done(
            &mut domain,
            Done::Refreshed { local_id: local, result: Ok(bundle(9, 6, &[track(1)], None)) },
            &[],
        );
        assert!(domain.take_library().is_empty());
        // The first answer (older than the refresh) still leaves one edit in flight.
        done(
            &mut domain,
            Done::TrackSynced { local_id: local, result: Ok(bundle(9, 7, &[track(1), track(2)], None)) },
            &[],
        );
        assert!(domain.take_library().is_empty());
        // The last answer drains the queue: the newest copy is applied, once.
        done(
            &mut domain,
            Done::TrackSynced {
                local_id: local,
                result: Ok(bundle(9, 8, &[track(1), track(2), track(3)], None)),
            },
            &[],
        );
        let cmds = domain.take_library();
        let [LibraryCmd::SyncCollabPlaylist { tracks, .. }] = &cmds[..] else { panic!("{cmds:?}") };
        assert_eq!(tracks.len(), 3);
        assert!(domain.inflight.is_empty() && domain.deferred.is_empty());
        // With nothing in flight a refresh applies at once.
        done(
            &mut domain,
            Done::Refreshed { local_id: local, result: Ok(bundle(9, 9, &[track(1)], None)) },
            &[],
        );
        assert_eq!(domain.take_library().len(), 1);
    }

    #[test]
    fn a_failed_edit_does_not_leave_the_waiting_copy_stuck() {
        let local = Uuid::from_u128(1);
        let mut domain = with_binding(collaborator(1, 9, CollabRole::Collaborator));
        domain.sync_track_added(local, track(2), &mut Vec::new());
        done(
            &mut domain,
            Done::Refreshed { local_id: local, result: Ok(bundle(9, 6, &[track(1)], None)) },
            &[],
        );
        assert!(domain.take_library().is_empty());
        done(&mut domain, Done::TrackSynced { local_id: local, result: Err(CollabError::Unavailable) }, &[]);
        assert_eq!(domain.take_library().len(), 1, "the waiting copy comes in once the queue is empty");
        assert!(matches!(last_event(&domain), Some(CollabEvent::Synced { .. })));
        assert!(
            domain
                .view
                .events
                .iter()
                .any(|r| matches!(&r.event, CollabEvent::Failed(m) if m.contains("non riuscita")))
        );
    }

    #[test]
    fn a_token_is_never_sent_to_another_share_host() {
        let local = Uuid::from_u128(1);
        let mut foreign = collaborator(1, 9, CollabRole::Collaborator);
        foreign.share_host = "evil.example".into();
        let mut domain = with_binding(foreign);
        let list = [playlist(1, vec![])];
        let mut effects = Vec::new();
        domain.sync_track_added(local, track(2), &mut effects);
        domain.sync_track_removed(local, track(2).id, &mut effects);
        domain.apply(CollabCmd::Refresh(local), ctx(&list), Instant::now(), &mut effects);
        domain.apply(
            CollabCmd::RevokeCollaborator { id: local, handle: "luca".into() },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        domain.apply(CollabCmd::RotateInvite { id: local }, ctx(&list), Instant::now(), &mut effects);
        assert!(effects.is_empty(), "{effects:?}");
        assert!(domain.inflight.is_empty());
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(m)) if m.contains("evil.example")));

        // On its own host the same binding works.
        let mut domain = with_binding(collaborator(1, 9, CollabRole::Collaborator));
        let mut effects = Vec::new();
        domain.sync_track_added(local, track(2), &mut effects);
        assert_eq!(jobs(&effects).len(), 1);
    }

    #[test]
    fn a_store_from_before_hosts_were_kept_adopts_the_host_in_use() {
        let dir = std::env::temp_dir().join(format!("psytify-collab-state-{}", Uuid::new_v4()));
        let path = CollabStore::file_in(&dir);
        let mut legacy = collaborator(1, 9, CollabRole::Collaborator);
        legacy.share_host.clear();
        let mut store = CollabStore::default();
        store.insert(legacy);
        store.save(Some(&path)).unwrap();
        let domain = Collab::new(String::new(), Some(path.clone()));
        assert_eq!(
            domain.store.get(Uuid::from_u128(1)).map(|b| b.share_host.clone()),
            Some(share_host(config::DEFAULT_SHARE_BASE_URL))
        );
        // The guest handle was made and is kept for the next start.
        let again = Collab::new(String::new(), Some(path));
        assert_eq!(again.view.guest_handle, domain.view.guest_handle);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn joining_without_room_for_the_playlist_keeps_no_orphan_binding() {
        let mut domain = Collab::default();
        let full: Vec<Playlist> = (1..=MAX_PLAYLISTS as u128).map(|i| playlist(1000 + i, vec![])).collect();
        done(&mut domain, Done::Accepted { result: Ok(bundle(9, 2, &[track(1)], Some("tok"))) }, &full);
        assert!(domain.store.values().next().is_none());
        assert!(domain.take_library().is_empty());
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(m)) if m.contains("playlist")));

        // With room it joins; a playlist the person already has is updated even when the library is full.
        done(&mut domain, Done::Accepted { result: Ok(bundle(9, 2, &[track(1)], Some("tok"))) }, &[]);
        assert!(domain.has_binding(Uuid::from_u128(9)));
        assert_eq!(domain.take_library().len(), 1);
        let mut again: Vec<Playlist> = full;
        again[0].id = Uuid::from_u128(9);
        done(&mut domain, Done::Accepted { result: Ok(bundle(9, 3, &[track(1)], Some("tok2"))) }, &again);
        assert!(matches!(last_event(&domain), Some(CollabEvent::Accepted { .. })));
    }

    #[test]
    fn a_revoke_replaces_the_stored_invite_code_and_drops_the_collaborator() {
        let local = Uuid::from_u128(1);
        let mut binding = collaborator(1, 1, CollabRole::Owner);
        binding.invite_code = Some("OLDCODE1".into());
        binding.contributors = vec![
            CollabContributor {
                handle: "mario".into(),
                display_name: "M".into(),
                role: CollabRole::Owner,
                joined_at: 1,
            },
            CollabContributor {
                handle: "luca".into(),
                display_name: "L".into(),
                role: CollabRole::Collaborator,
                joined_at: 2,
            },
        ];
        let mut domain = with_binding(binding);
        let mut effects = Vec::new();
        let list = [playlist(1, vec![])];
        domain.apply(
            CollabCmd::RevokeCollaborator { id: local, handle: "Luca".into() },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        assert!(matches!(&jobs(&effects)[..], [Job::Revoke { handle, .. }] if handle == "Luca"));
        done(
            &mut domain,
            Done::Revoked {
                local_id: local,
                handle: "Luca".into(),
                result: Ok(RevokeOutcome {
                    contributors: Vec::new(),
                    invite_code: Some("NEWCODE1".into()),
                    updated_at: Some(11),
                }),
            },
            &[],
        );
        let kept = domain.store.get(local).unwrap();
        assert_eq!(kept.invite_code.as_deref(), Some("NEWCODE1"));
        assert_eq!(kept.contributors.len(), 1);
        assert_eq!(kept.updated_at, 11);
        assert_eq!(
            domain.view.playlists.get(&local).and_then(|i| i.invite_url.as_deref()),
            Some("https://sharemusic.psymariux.dev/collab/NEWCODE1")
        );
        // An invalid handle is refused before any request.
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::RevokeCollaborator { id: local, handle: "a/b".into() },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        assert!(effects.is_empty());
    }

    #[test]
    fn a_corrupt_store_is_told_once_when_the_core_starts() {
        let dir = std::env::temp_dir().join(format!("psytify-collab-state-{}", Uuid::new_v4()));
        let path = CollabStore::file_in(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, b"not json").unwrap();
        let mut domain = Collab::new(String::new(), Some(path.clone()));
        assert!(domain.view.events.is_empty());
        domain.start();
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(m)) if m.contains("collab.json.bak")));
        domain.start();
        assert_eq!(domain.view.events.len(), 1);
        assert!(path.with_extension("json.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    fn named(local: u128, remote: u128, slug: Option<&str>, public: bool) -> CollabBinding {
        CollabBinding {
            slug: slug.map(str::to_owned),
            public,
            invite_code: Some("INVITE99".into()),
            ..collaborator(local, remote, CollabRole::Owner)
        }
    }

    #[test]
    fn a_name_link_to_ones_own_playlist_names_the_local_copy() {
        // Local playlist 1 is bound to the share site's playlist 7.
        let mut domain = with_binding(named(1, 7, Some("mix-abc123"), false));
        let mut found = bundle(7, 1, &[], None);
        found.playlist.owner_handle = "mario".into();
        done(&mut domain, Done::SlugResolved { result: Ok(found) }, &[]);
        assert!(matches!(
            last_event(&domain),
            Some(CollabEvent::PlaylistResolved { id, local: Some(local), .. })
                if *id == Uuid::from_u128(7) && *local == Uuid::from_u128(1)
        ));
    }

    #[test]
    fn a_published_playlist_is_shared_by_its_name_and_the_link_is_told_with_the_event() {
        let mut domain = Collab::default();
        let mut reply = bundle(1, 3, &[], Some("owner-token"));
        reply.playlist.slug = Some("notte-k7qxm3".into());
        reply.playlist.invite_code = Some("ABCD1234".into());
        done(
            &mut domain,
            Done::Published {
                local_id: Uuid::from_u128(1),
                share_only: true,
                public: None,
                result: Ok(Published { bundle: reply, merged: None }),
            },
            &[],
        );
        assert!(matches!(
            last_event(&domain),
            Some(CollabEvent::Shared { url, .. }) if url == "https://sharemusic.psymariux.dev/p/mario/notte-k7qxm3"
        ));
        let info = domain.view.playlists.get(&Uuid::from_u128(1)).unwrap();
        assert_eq!(info.slug.as_deref(), Some("notte-k7qxm3"));
        assert_eq!(info.share_url, "https://sharemusic.psymariux.dev/p/mario/notte-k7qxm3");
        // The view gives the same link for the remote id; an unknown playlist falls back to the id.
        assert_eq!(
            domain.view.share_url("mario", Uuid::from_u128(1)),
            "https://sharemusic.psymariux.dev/p/mario/notte-k7qxm3"
        );
        assert_eq!(
            domain.view.share_url("mario", Uuid::from_u128(9)),
            format!("https://sharemusic.psymariux.dev/p/mario/{}", Uuid::from_u128(9))
        );
        assert!(
            domain.view.has_share_name(Uuid::from_u128(1)) && !domain.view.has_share_name(Uuid::from_u128(9))
        );
    }

    #[test]
    fn sharing_a_playlist_from_before_names_publishes_again_to_get_one() {
        let mut domain = with_binding(named(1, 1, None, false));
        let list = [playlist(1, vec![track(1)])];
        let mut effects = Vec::new();
        domain.apply(CollabCmd::Share { id: Uuid::from_u128(1) }, ctx(&list), Instant::now(), &mut effects);
        let [Job::Publish { existing_token, share_only: true, public: None, .. }] = &jobs(&effects)[..]
        else {
            panic!("{effects:?}")
        };
        assert_eq!(existing_token.as_deref(), Some("secret-token"));
        // With a name there is nothing to do, and a joined playlist is never published by the joiner.
        let mut domain = with_binding(named(1, 1, Some("notte-k7qxm3"), false));
        let mut effects = Vec::new();
        domain.apply(CollabCmd::Share { id: Uuid::from_u128(1) }, ctx(&list), Instant::now(), &mut effects);
        assert!(jobs(&effects).is_empty());
        // ...but the link it already has is handed back, so the page waiting for it can copy it.
        assert!(matches!(
            last_event(&domain),
            Some(CollabEvent::Shared { url, .. }) if url == "https://sharemusic.psymariux.dev/p/mario/notte-k7qxm3"
        ));
    }

    #[test]
    fn sharing_a_playlist_that_is_syncing_says_so_instead_of_staying_silent() {
        let mut domain = with_binding(named(1, 1, None, false));
        let list = [playlist(1, vec![track(1)])];
        let mut effects = Vec::new();
        domain.apply(CollabCmd::Share { id: Uuid::from_u128(1) }, ctx(&list), Instant::now(), &mut effects);
        assert_eq!(jobs(&effects).len(), 1);
        let mut effects = Vec::new();
        domain.apply(CollabCmd::Share { id: Uuid::from_u128(1) }, ctx(&list), Instant::now(), &mut effects);
        assert!(jobs(&effects).is_empty());
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(_))));
    }

    #[test]
    fn changing_visibility_while_busy_says_so_instead_of_staying_silent() {
        let local = Uuid::from_u128(1);
        let mut domain = with_binding(named(1, 1, Some("notte-k7qxm3"), false));
        let list = [playlist(1, vec![track(1)])];
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::SetPublic { id: local, public: true },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        assert_eq!(jobs(&effects).len(), 1);
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::SetPublic { id: local, public: false },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        assert!(jobs(&effects).is_empty());
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(msg)) if msg == BUSY_MESSAGE));
    }

    #[test]
    fn making_a_named_playlist_public_patches_it_and_remembers_the_answer() {
        let local = Uuid::from_u128(1);
        let mut domain = with_binding(named(1, 1, Some("notte-k7qxm3"), false));
        let list = [playlist(1, vec![])];
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::SetPublic { id: local, public: true },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        let [Job::SetPublic { handle, reference, owner_token, public: true, .. }] = &jobs(&effects)[..]
        else {
            panic!("{effects:?}")
        };
        assert_eq!(
            (handle.as_str(), reference.as_str(), owner_token.as_str()),
            ("mario", "notte-k7qxm3", "secret-token")
        );
        assert!(domain.view.busy.contains(&local));
        done(&mut domain, Done::PublicSet { local_id: local, result: Ok(true) }, &[]);
        assert!(!domain.view.busy.contains(&local));
        assert!(domain.store.get(local).unwrap().public && domain.view.playlists[&local].public);
        assert!(matches!(last_event(&domain), Some(CollabEvent::VisibilityChanged { public: true, .. })));
        // A refusal keeps the flag and says so.
        done(
            &mut domain,
            Done::PublicSet { local_id: local, result: Err(CollabError::Rejected("No.".into())) },
            &[],
        );
        assert!(domain.store.get(local).unwrap().public);
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(m)) if m == "No."));
    }

    #[test]
    fn a_playlist_not_yet_shared_is_published_public_and_a_joined_one_cannot_be_changed() {
        let mut domain = Collab::default();
        let list = [playlist(1, vec![track(1)])];
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::SetPublic { id: Uuid::from_u128(1), public: true },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        let [Job::Publish { existing_token: None, share_only: true, public: Some(true), .. }] =
            &jobs(&effects)[..]
        else {
            panic!("{effects:?}")
        };
        let mut reply = bundle(1, 3, &[], Some("owner-token"));
        reply.playlist.slug = Some("notte-k7qxm3".into());
        reply.playlist.public = true;
        done(
            &mut domain,
            Done::Published {
                local_id: Uuid::from_u128(1),
                share_only: true,
                public: Some(true),
                result: Ok(Published { bundle: reply, merged: None }),
            },
            &[],
        );
        assert!(matches!(last_event(&domain), Some(CollabEvent::VisibilityChanged { public: true, .. })));
        assert!(domain.store.get(Uuid::from_u128(1)).unwrap().public);

        let mut domain = with_binding(collaborator(2, 2, CollabRole::Collaborator));
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::SetPublic { id: Uuid::from_u128(2), public: true },
            ctx(&list),
            Instant::now(),
            &mut effects,
        );
        assert!(effects.is_empty());
        assert!(matches!(last_event(&domain), Some(CollabEvent::Failed(_))));
    }

    #[test]
    fn a_profiles_public_playlists_are_kept_and_a_name_link_is_resolved_to_its_playlist() {
        let mut domain = Collab::default();
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::LoadPublicPlaylists { handle: "luca".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        assert!(matches!(&jobs(&effects)[..], [Job::PublicPlaylists { handle, .. }] if handle == "luca"));
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::LoadPublicPlaylists { handle: "a/b".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        assert!(effects.is_empty());

        let listed = PublicPlaylist {
            id: Uuid::from_u128(7),
            slug: Some("mix-abc123".into()),
            title: "Mix".into(),
            owner_handle: "luca".into(),
            owner_name: "Luca".into(),
            cover_url: None,
            track_count: 3,
            updated_at: 1,
        };
        done(
            &mut domain,
            Done::PublicPlaylists { handle: "luca".into(), result: Ok(vec![listed.clone()]) },
            &[],
        );
        let kept = domain.view.profile_playlists.as_ref().unwrap();
        assert_eq!((kept.handle.as_str(), kept.playlists.len()), ("luca", 1));
        // A failed read leaves what is shown as it is, and says nothing.
        let events = domain.view.events.len();
        done(
            &mut domain,
            Done::PublicPlaylists { handle: "luca".into(), result: Err(CollabError::Unavailable) },
            &[],
        );
        assert_eq!(domain.view.events.len(), events);
        assert_eq!(domain.view.profile_playlists.as_ref().unwrap().playlists, vec![listed]);

        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::ResolveSlug { handle: "luca".into(), slug: "mix-abc123".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        assert!(matches!(&jobs(&effects)[..], [Job::ResolveSlug { slug, .. }] if slug == "mix-abc123"));
        let mut found = bundle(7, 1, &[], None);
        found.playlist.owner_handle = "luca".into();
        done(&mut domain, Done::SlugResolved { result: Ok(found) }, &[]);
        assert!(matches!(
            last_event(&domain),
            Some(CollabEvent::PlaylistResolved { handle, id, local: None })
                if handle == "luca" && *id == Uuid::from_u128(7)
        ));
        let mut effects = Vec::new();
        domain.apply(
            CollabCmd::ResolveSlug { handle: "luca".into(), slug: "Not Valid".into() },
            ctx(&[]),
            Instant::now(),
            &mut effects,
        );
        assert!(effects.is_empty());
    }
}
