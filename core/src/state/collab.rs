//! Collaborative playlists state domain (`core/src/collab.rs` + Worker `/api/v1/collab/...`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use uuid::Uuid;

use crate::api::Track;
use crate::catalog::Load;
use crate::collab::{
    CollabBinding, CollabBundle, CollabClient, CollabContributor, CollabError, CollabRole, CollabStore,
    PublishRequest, collab_invite_url, effective_handle,
};
use crate::config::{self, Playlist};
use crate::effect::{self, Effect};
use crate::state::library::LibraryCmd;

const EVENTS: usize = 32;

/// Commands for collaborative playlists and shared playlist links.
#[derive(Debug, Clone)]
pub enum CollabCmd {
    /// Publishes a playlist (if needed) and generates/returns its collaborative invite link.
    CreateInvite { id: Uuid },
    /// Rotates the invite code (owner only).
    RotateInvite { id: Uuid },
    /// Accepts a `psytify://collab/<code>` invite code and joins the playlist.
    AcceptInvite { code: String },
    /// Refreshes contributors and remote tracks for a collaborative playlist.
    Refresh(Uuid),
    /// Owner-only: revokes a collaborator by handle.
    RevokeCollaborator { id: Uuid, handle: String },
    /// Opens a shared playlist (`psytify://playlist/<handle>/<id>`) from the Worker.
    OpenShared { handle: String, id: Uuid },
    /// Publishes a playlist so its public link (`/p/<handle>/<id>`) resolves. Frontends copy the
    /// link themselves right away; the failure (Worker down) comes back as an event.
    Share { id: Uuid },
}

/// Public summary of a collaborative playlist binding exposed in [`CollabView`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabInfo {
    pub local_playlist_id: Uuid,
    pub remote_playlist_id: Uuid,
    pub owner_handle: String,
    pub invite_code: Option<String>,
    pub invite_url: Option<String>,
    pub role: CollabRole,
    pub contributors: Vec<CollabContributor>,
}

/// Events emitted by the collab domain for frontend notices & clipboard actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabEvent {
    InviteReady { playlist_id: Uuid, invite_code: String, url: String },
    Accepted { playlist_id: Uuid, title: String },
    Synced { playlist_id: Uuid },
    Shared { playlist_id: Uuid },
    Revoked { playlist_id: Uuid, handle: String },
    Failed(String),
}

impl CollabEvent {
    pub fn message(&self) -> String {
        match self {
            Self::InviteReady { .. } => "Link invito collaborativo copiato".to_owned(),
            Self::Accepted { title, .. } => format!("Ti sei unito alla playlist «{title}»"),
            Self::Synced { .. } => "Playlist collaborativa sincronizzata".to_owned(),
            Self::Shared { .. } => "Playlist pubblicata: il link è attivo".to_owned(),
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

/// Frontend-visible snapshot of collaborative playlists.
#[derive(Debug, Clone, Default)]
pub struct CollabView {
    pub share_base_url: String,
    pub playlists: HashMap<Uuid, CollabInfo>,
    pub busy: HashSet<Uuid>,
    pub opened_shared: Option<Load<Arc<CollabBundle>>>,
    pub events: VecDeque<CollabRaised>,
}

#[derive(Debug)]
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
        /// Only the public link was asked for: no invite is announced.
        share_only: bool,
    },
    RotateInvite {
        client: CollabClient,
        share_base_url: String,
        local_id: Uuid,
        remote_id: Uuid,
        owner_token: String,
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

#[derive(Debug)]
pub(crate) enum Done {
    Published { local_id: Uuid, share_only: bool, result: Result<CollabBundle, CollabError> },
    Rotated { local_id: Uuid, result: Result<String, CollabError> },
    Accepted { result: Result<CollabBundle, CollabError> },
    Refreshed { local_id: Uuid, result: Result<CollabBundle, CollabError> },
    TrackSynced { local_id: Uuid, result: Result<CollabBundle, CollabError> },
    Revoked { local_id: Uuid, handle: String, result: Result<CollabBundle, CollabError> },
    OpenedShared { result: Result<CollabBundle, CollabError> },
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
                share_only,
            } => {
                let result = client
                    .publish_playlist(PublishRequest {
                        share_base_url: &share_base_url,
                        playlist_id,
                        title: &title,
                        owner_handle: &owner_handle,
                        owner_name: &owner_name,
                        tracks: &tracks,
                        existing_owner_token: existing_token.as_deref(),
                    })
                    .await;
                Done::Published { local_id: playlist_id, share_only, result }
            }
            Self::RotateInvite { client, share_base_url, local_id, remote_id, owner_token } => {
                let result = client.rotate_invite(&share_base_url, remote_id, &owner_token).await;
                Done::Rotated { local_id, result }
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
        }
    }

    pub(crate) fn lost(&self) -> Done {
        match self {
            Self::Publish { playlist_id, share_only, .. } => Done::Published {
                local_id: *playlist_id,
                share_only: *share_only,
                result: Err(CollabError::Unavailable),
            },
            Self::RotateInvite { local_id, .. } => {
                Done::Rotated { local_id: *local_id, result: Err(CollabError::Unavailable) }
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

#[derive(Debug)]
pub(crate) struct Collab {
    pub(crate) view: Arc<CollabView>,
    client: CollabClient,
    store: CollabStore,
    store_path: Option<PathBuf>,
    share_base_url: String,
    library_cmds: Vec<LibraryCmd>,
    seq: u64,
}

impl Default for Collab {
    fn default() -> Self {
        Self::new(config::DEFAULT_SHARE_BASE_URL.to_owned(), None)
    }
}

impl Collab {
    pub(crate) fn new(share_base_url: String, store_path: Option<PathBuf>) -> Self {
        let store = CollabStore::load(store_path.as_deref());
        let share_base_url = config::share_base_url(&share_base_url);
        let mut domain = Self {
            view: Arc::new(CollabView { share_base_url: share_base_url.clone(), ..CollabView::default() }),
            client: CollabClient::new(),
            store,
            store_path,
            share_base_url,
            library_cmds: Vec::new(),
            seq: 0,
        };
        domain.sync_view_map();
        domain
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

    pub(crate) fn sync_track_added(&self, local_id: Uuid, track: Track, effects: &mut Vec<Effect>) {
        let Some(binding) = self.store.get(local_id) else { return };
        effects.push(Effect::Run(effect::Job::Collab(Job::AddTrack {
            client: self.client.clone(),
            share_base_url: self.share_base_url.clone(),
            local_id,
            remote_id: binding.remote_playlist_id,
            token: binding.auth_token.clone(),
            track: Box::new(track),
        })));
    }

    pub(crate) fn sync_track_removed(&self, local_id: Uuid, track_id: Uuid, effects: &mut Vec<Effect>) {
        let Some(binding) = self.store.get(local_id) else { return };
        effects.push(Effect::Run(effect::Job::Collab(Job::RemoveTrack {
            client: self.client.clone(),
            share_base_url: self.share_base_url.clone(),
            local_id,
            remote_id: binding.remote_playlist_id,
            token: binding.auth_token.clone(),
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
        let handle = effective_handle(ctx.handle);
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
                let existing_token = self.store.get(id).map(|b| b.auth_token.clone());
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
                    share_only: false,
                })));
            }
            CollabCmd::Share { id } => {
                // Bound playlists (owned or joined) are already on the Worker.
                if self.store.get(id).is_some() || self.view.busy.contains(&id) {
                    return;
                }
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
                    existing_token: None,
                    share_only: true,
                })));
            }
            CollabCmd::RotateInvite { id } => {
                let Some(binding) = self.store.get(id).cloned() else {
                    self.apply(CollabCmd::CreateInvite { id }, ctx, _now, effects);
                    return;
                };
                if binding.role != CollabRole::Owner {
                    self.raise(CollabEvent::Failed(
                        "Solo il proprietario può rigenerare il link di invito.".into(),
                    ));
                    return;
                }
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::RotateInvite {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    local_id: id,
                    remote_id: binding.remote_playlist_id,
                    owner_token: binding.auth_token,
                })));
            }
            CollabCmd::AcceptInvite { code } => {
                let code = code.trim().to_owned();
                if code.is_empty() {
                    self.raise(CollabEvent::Failed("Codice invito mancante.".into()));
                    return;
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
                let Some(binding) = self.store.get(id) else { return };
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::Refresh {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
                    local_id: id,
                    remote_id: binding.remote_playlist_id,
                    token: (binding.role == CollabRole::Owner).then(|| binding.auth_token.clone()),
                })));
            }
            CollabCmd::RevokeCollaborator { id, handle } => {
                let Some(binding) = self.store.get(id).cloned() else { return };
                if binding.role != CollabRole::Owner {
                    self.raise(CollabEvent::Failed(
                        "Solo il proprietario può rimuovere i collaboratori.".into(),
                    ));
                    return;
                }
                Arc::make_mut(&mut self.view).busy.insert(id);
                effects.push(Effect::Run(effect::Job::Collab(Job::Revoke {
                    client: self.client.clone(),
                    share_base_url: self.share_base_url.clone(),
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

    pub(crate) fn done(&mut self, done: Done, _now: Instant, _effects: &mut Vec<Effect>) {
        match done {
            Done::Published { local_id, share_only, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(bundle) => {
                        let existing_token = self.store.get(local_id).map(|b| b.auth_token.clone());
                        let Some(token) = bundle.auth_token.clone().or(existing_token) else {
                            self.raise(CollabEvent::Failed("Token collaborativo mancante.".into()));
                            return;
                        };
                        let invite_code = bundle.playlist.invite_code.clone().unwrap_or_default();
                        let binding = CollabBinding {
                            local_playlist_id: local_id,
                            remote_playlist_id: bundle.playlist.id,
                            owner_handle: bundle.playlist.owner_handle.clone(),
                            invite_code: bundle.playlist.invite_code.clone(),
                            role: bundle.role.unwrap_or(CollabRole::Owner),
                            auth_token: token,
                            contributors: bundle.contributors.clone(),
                        };
                        self.store.insert(binding);
                        let _ = self.store.save(self.store_path.as_deref());
                        self.sync_view_map();
                        if share_only {
                            self.raise(CollabEvent::Shared { playlist_id: local_id });
                        } else {
                            let url = collab_invite_url(&self.share_base_url, &invite_code);
                            self.raise(CollabEvent::InviteReady { playlist_id: local_id, invite_code, url });
                        }
                    }
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            Done::Rotated { local_id, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(invite_code) => {
                        if let Some(mut binding) = self.store.get(local_id).cloned() {
                            binding.invite_code = Some(invite_code.clone());
                            self.store.insert(binding);
                            let _ = self.store.save(self.store_path.as_deref());
                            self.sync_view_map();
                        }
                        let url = collab_invite_url(&self.share_base_url, &invite_code);
                        self.raise(CollabEvent::InviteReady { playlist_id: local_id, invite_code, url });
                    }
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            Done::Accepted { result } => match result {
                Ok(bundle) => {
                    let local_id = self
                        .store
                        .find_by_remote(bundle.playlist.id)
                        .map_or(bundle.playlist.id, |b| b.local_playlist_id);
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
                    };
                    self.store.insert(binding);
                    let _ = self.store.save(self.store_path.as_deref());
                    self.sync_view_map();
                    let tracks: Vec<Track> = bundle.tracks.into_iter().map(Track::from).collect();
                    let title = bundle.playlist.title.clone();
                    self.library_cmds.push(LibraryCmd::SyncCollabPlaylist {
                        id: local_id,
                        name: title.clone(),
                        tracks,
                    });
                    self.raise(CollabEvent::Accepted { playlist_id: local_id, title });
                }
                Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
            },
            Done::Refreshed { local_id, result } | Done::TrackSynced { local_id, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(bundle) => {
                        if let Some(mut binding) = self.store.get(local_id).cloned() {
                            binding.contributors = bundle.contributors.clone();
                            // The Worker only returns the code to the owner: a reply without it
                            // never erases the one already known.
                            if let Some(code) = bundle.playlist.invite_code.clone() {
                                binding.invite_code = Some(code);
                            }
                            self.store.insert(binding);
                            let _ = self.store.save(self.store_path.as_deref());
                            self.sync_view_map();
                        }
                        let tracks: Vec<Track> = bundle.tracks.into_iter().map(Track::from).collect();
                        self.library_cmds.push(LibraryCmd::SyncCollabPlaylist {
                            id: local_id,
                            name: bundle.playlist.title,
                            tracks,
                        });
                        self.raise(CollabEvent::Synced { playlist_id: local_id });
                    }
                    Err(CollabError::Unauthorized) => {
                        self.store.remove(local_id);
                        let _ = self.store.save(self.store_path.as_deref());
                        self.sync_view_map();
                        self.raise(CollabEvent::Failed(CollabError::Unauthorized.to_string()));
                    }
                    Err(err) => self.raise(CollabEvent::Failed(err.to_string())),
                }
            }
            Done::Revoked { local_id, handle, result } => {
                Arc::make_mut(&mut self.view).busy.remove(&local_id);
                match result {
                    Ok(bundle) => {
                        if let Some(mut binding) = self.store.get(local_id).cloned() {
                            binding.contributors = bundle.contributors;
                            self.store.insert(binding);
                            let _ = self.store.save(self.store_path.as_deref());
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

    fn sync_view_map(&mut self) {
        let mut map = HashMap::new();
        for binding in self.store.values() {
            let invite_url =
                binding.invite_code.as_deref().map(|code| collab_invite_url(&self.share_base_url, code));
            map.insert(
                binding.local_playlist_id,
                CollabInfo {
                    local_playlist_id: binding.local_playlist_id,
                    remote_playlist_id: binding.remote_playlist_id,
                    owner_handle: binding.owner_handle.clone(),
                    invite_code: binding.invite_code.clone(),
                    invite_url,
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
