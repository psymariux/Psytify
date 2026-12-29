# Desktop function inventory

What the Psytify desktop app does before the redesign. Dated 2026-12-28, version 0.9.0 (commit 4afdd32).
The rule: no function may disappear. After each screen is rebuilt, go through its section and tick every line that still works, "States" lines included.
A function may move or change shape; write the new place beside the line. Menus and shortcuts have their own sections.
Italian text in quotes is what the app shows. Built from reading the code; nothing here was checked on a running app.
Track rows play on a single click or Enter everywhere (a second click of a double click is ignored).

## Window and title bar
- [ ] Move the window by dragging the empty title bar
- [ ] Double click the title bar: maximise or restore; leaves full screen when in it
- [ ] Resize by dragging edges and corners, with resize cursors (not on Windows, where the system does it)
- [ ] Back and forward through page history: title bar arrows, Alt+Left/Right, mouse side buttons
- [ ] Open "Novità" from the title bar, with unread count (capped at 99)
- [ ] Open Settings from the title bar
- [ ] Account pill: signed out opens sign-in; signed in opens own profile; without a username opens Friends
- [ ] Minimise; maximise/restore; leave full screen (same button, label follows the state); close
- [ ] Full screen on and off with F11, also while typing
- [ ] States: account pill hidden (sign-in not configured), "Accesso in corso…", "Accedi", avatar and truncated name; open page's button highlighted; minimum window size

## App-wide and system
- [ ] In-app notices (toasts) above the player bar: one at a time, up to 3 waiting, timed, errors styled, no click
- [ ] Notices cover: playback errors and skips, radio, sleep timer, autoplay, downloads, updates, settings not saved, links, social, Jam, Connect, collaboration, core failed to start, audio device error
- [ ] Update banner under the title bar: "Aggiorna ora", progress with percent, installing and restart, "Apri cartella", close; hidden on the full-screen stage
- [ ] Tray (Linux, Windows): disabled track line, Play/Pausa, "Successivo", "Precedente", "Mostra Psytify"/"Nascondi", "Esci"
- [ ] Tray tooltip "Psytify · title — artist"; on Windows a left click shows or hides the window
- [ ] Close button and window manager close: hide to tray when the tray is up and the setting is on (default), else quit
- [ ] Music keeps playing while hidden; reopening the window starts at Home; a vanished tray brings the window back
- [ ] System media controls (MPRIS, Windows SMTC): media keys, play, pause, next, previous, seek, set position, volume, raise window; shows title, artist, cover, position
- [ ] Quit saves settings first (waits up to 3 s)
- [ ] Opening animation on a plain start; any click or key skips it; reduced motion makes it a single fade
- [ ] Zoom: Ctrl+=, Ctrl++, Ctrl+-, Ctrl+0 (automatic, follows window width); choice is saved
- [ ] Tab and Shift+Tab move between controls; Enter activates the focused row or tile
- [ ] Deep links `psytify://` and `https://sharemusic.psymariux.dev/`: join Jam, open playlist (own copy or the public one), playlist by name, collaboration invite (asks before joining), play a track at a position
- [ ] A second launch with a link hands it to the running app (Unix)
- [ ] Command line: `--search`, `--now`, `--queue`, `--lyrics`, `--video`, `--focus`, `--page`, `--no-intro`, `--play-first-official`, `--gallery`, `--fixture`, `--help`, a link
- [ ] States: link while the core is down, track not available, playlist cap reached (all as notices); bad argument exits with code 2

## Sidebar
- [ ] Go to Home, Cerca (focuses the field), DJ, Jam, Amici
- [ ] Count badges on Amici (friend requests) and Jam (invites); live bars on DJ while it plays
- [ ] Jam card while in a room: avatars, "+N", head count; click opens Jam
- [ ] Collapse to rail and expand: header buttons, Ctrl+B (saved); on a narrow window it opens over the page
- [ ] Narrow overlay closes on a click outside or when a page is chosen
- [ ] "La tua libreria" title and "Tutta la libreria" link open the Library page
- [ ] Filter the library: magnifier opens a "Filtra" field (matches title and subtitle), X closes and clears it
- [ ] Chips "Playlist", "Album", "Artisti"; click the active chip to clear
- [ ] Rows for liked songs and "Scaricati" (pinned, pin icon on hover), playlists, albums, artists: click opens
- [ ] "Scaricati" row shows "N in corso" while downloading; the playing list's row shows the equaliser
- [ ] Rail: covers only, tooltip "title · subtitle"
- [ ] States: "Niente per «…»", "Gli album che salvi compaiono qui.", "Gli artisti che segui compaiono qui."; rail has no Jam card and no link to the Library page

## Player bar
- [ ] Cover (tooltip "In riproduzione") and title open or close the now-playing panel
- [ ] Artist name opens the artist
- [ ] Right click on the track info opens the track menu
- [ ] Heart: like or unlike
- [ ] Shuffle; previous; play/pause; next; repeat (off, whole queue, one track)
- [ ] Seek by click or drag, hover shows the time; mouse wheel steps 5%; Left/Right when focused
- [ ] Elapsed and total time
- [ ] Mute button
- [ ] Volume by click, drag, mouse wheel (5%), Left/Right when focused; hover shows percent; saved on release
- [ ] Jam chip: "Live", tooltip with code and head count; opens Jam
- [ ] Clip button: toggle the video clip; Shift+click plays it full screen
- [ ] Connect button, and pill "In riproduzione su NAME" when a remote device plays: open the Connect panel
- [ ] Lyrics, queue and full-screen stage ("Palco") buttons, lit when open
- [ ] States: "Nessun brano"; red error in place of the artist; disabled when nothing to play; Jam connecting spinner; clip not available; controls drop out as the window narrows (volume slider first)

## Side panel: now playing
- [ ] Opens by itself with the first track or a restored queue; steps away on a narrow window and returns when wide
- [ ] Close button; tabs switch between now playing, queue, lyrics
- [ ] Resize: drag the left edge, double click for automatic width, Left/Right when the edge is focused (tooltip says so); saved
- [ ] A floating panel (narrow window) closes on a click on the veil or Esc
- [ ] "Altro" button and right click on the title open the track menu
- [ ] Artist name opens the artist; heart likes
- [ ] Line with album, "N di M" queue position and LOSSLESS badge
- [ ] Jam mark opens Jam
- [ ] Cover / Video switch when a clip is offered
- [ ] Lyrics card: click it or "Ingrandisci il testo" (tooltip F) to open the stage
- [ ] "Dopo" line shows the next track and opens the queue
- [ ] States: "Niente in riproduzione"; "Non riproducibile"; "La coda finisce qui"

## Side panel: queue
- [ ] Header with track count and total duration
- [ ] Click a row to play it (playing row has the equaliser; list scrolls to it; added rows slide in)
- [ ] Remove a row: X on hover ("Rimuovi dalla coda")
- [ ] Right click a row: track menu
- [ ] "Svuota" clears the queue
- [ ] States: "La coda è vuota"; playing, paused, buffering, error on the current row. No drag reorder

## Side panel: lyrics
- [ ] Synced lyrics follow the song, current line bright, pause dots; click a verse to seek
- [ ] Plain lyrics scroll by hand
- [ ] "Riprova" after a failed load; header with cover, title, artist; credit "Testi da LRCLIB"
- [ ] States: no track, loading skeleton, failed, "Nessun testo per questo brano", synced, plain

## Connect panel
- [ ] Refresh the device list ("Cerca dispositivi"); close
- [ ] Take playback back to this computer (device card, or "Riprendi qui" on the remote banner)
- [ ] Disconnect from the remote device
- [ ] Pick a device from the list to play there
- [ ] Pair with a 6-digit PIN: type, Enter or "Connetti"; "Annulla"
- [ ] Without account: show this computer's PIN and "Rigenera" it
- [ ] States: no devices (three help lines), connecting, connected (check mark), "Richiede PIN", PIN error, "Controllato da NAME"

## Full-screen stage and video clip
- [ ] Open the stage: F, the bar button, lyrics enlarge; large cover reacting to the bass; player bar stays
- [ ] Close: Esc, F, "Chiudi" (also closes when the queue empties)
- [ ] Show or hide lyrics; larger or smaller lyrics text
- [ ] Switch cover / clip on the stage
- [ ] Open queue or Settings from the stage toolbar
- [ ] Clip in the panel or on the stage: V toggles it; V again on the stage goes full screen
- [ ] Full-screen clip: moving the mouse shows controls (hidden after 3 s); double click leaves
- [ ] Full-screen controls: title, artist, seek with times, like, play, previous, next, shuffle, repeat, mute, volume, "Testo e copertina", exit (Esc)
- [ ] Retry a failed clip ("Riprova"); failure also raises a notice
- [ ] Turning the clip off is remembered, so it does not reopen full screen by itself
- [ ] States: no track, lyrics states as above, clip offered / loading / playing / failed; feature `video` off removes all clip controls

## Shared page behaviour
- [ ] Track row: click or Enter plays; heart ("Aggiungi ai preferiti"/"Rimuovi dai preferiti") shown when liked or on hover
- [ ] Track row download icon: download, cancel, retry or remove by state; queued, running, done and failed always visible
- [ ] Track row "Altro" on hover and right click: track menu
- [ ] Track row artist and album links; "Non disponibile" rows are dimmed and inert
- [ ] Card tiles: click opens, hover play button plays or pauses, Enter or Space, right click menu where listed below
- [ ] Horizontal shelves: arrows "Indietro"/"Avanti" when overflowing, horizontal wheel or Shift+wheel, "Mostra tutto"
- [ ] Album and playlist header download: "Scarica tutto" or "Scarica i brani disponibili", progress pill that cancels the batch, "Rimuovi tutti i download"
- [ ] Scroll position is kept when rows change; layout follows zoom and width

## Home
- [ ] Greeting by time of day
- [ ] Featured release: play/pause, open artist, open release, save album or like track, track "Altro"
- [ ] "Riprendi" tiles (up to 8: liked songs, 3 playlists, recent tracks): open or play, resume progress, right click menu
- [ ] "Creati per te" mixes: click opens, play button plays, tooltip with description, right click menu
- [ ] DJ card: open DJ, "Avvia DJ" / "Apri DJ", three request chips
- [ ] Wrapped card (in season only) opens Wrapped
- [ ] "Uscite recenti" and "Novità dai tuoi artisti" shelves: open, play, menu, "Nuovo" mark; "Apri Novità"
- [ ] "I tuoi artisti" / "Artisti nel catalogo": open, menu
- [ ] "Più ascoltati da te" rows (up to 10); "Ascoltati di recente" tiles
- [ ] "Album" tiles: open, play, menu
- [ ] "Il tuo ascolto": listened time, plays, most played artist
- [ ] "Dalla A alla Z" tracks: play from there, menu
- [ ] "Mostra tutto" / "Mostra meno" turns a shelf into a grid and back
- [ ] States: skeletons; "Il catalogo non ha risposto." with "Riprova"; per-section failed and empty notes; narrow layouts

## Search
- [ ] Search field on the page: results as you type (300 ms), Enter searches at once; X clears; Esc clears then leaves; "Ctrl K" hint; loading mark
- [ ] Field editing: caret, mouse selection, Home/End, Ctrl+A/C/X/V
- [ ] Ten genre cards run a search
- [ ] Recent searches: run, remove one ("Rimuovi dalla cronologia"), "Cancella tutto"
- [ ] Filters "Tutto", "Brani", "Artisti", "Album", "Playlist", "Lossless"
- [ ] Best match card: click opens or plays; "Riproduci"/"Apri" button; right click menu; side list "Brani" with "Mostra tutti"
- [ ] Artist, album and playlist shelves (official, catalogue, own): open, play, menu, "Mostra tutti" sets the filter
- [ ] Track rows from the official catalogue, the server, the library: play; heart, download, menu where shown
- [ ] Right click an official-catalogue row imports it and opens its menu; resting the mouse prefetches it
- [ ] Internet Archive results (with licence): click to play
- [ ] Pasted YouTube link: "Riproduci da YouTube" row or Enter
- [ ] Pasted playlist link: "Importa questa playlist" row or Enter
- [ ] Pasted Psytify link opens in the app; Ctrl+V outside a field takes a Psytify, video or playlist link
- [ ] States: idle, "Cerco…", per-source waiting and error rows, failed with "Riprova", "Nessun risultato", empty filter with "Mostra tutto"

## Library
- [ ] Summary of counts; "Nuova playlist"; "Importa" a playlist from a link
- [ ] Grid / list toggle (grid by default)
- [ ] "Psytify DJ" row opens DJ
- [ ] Liked songs: open, play all (grid), right click menu
- [ ] Playlists: open, play, right click menu; hover "Rinomina" and "Elimina la playlist" (list)
- [ ] Saved albums: open, play, menu
- [ ] Followed artists: open, menu
- [ ] States: "Nessuna playlist, per ora…"; album and artist sections hidden when empty

## Album
- [ ] "Riproduci"; "Riproduci in ordine casuale"
- [ ] "Salva nella libreria" / "Togli dalla libreria"
- [ ] Download all (header action)
- [ ] Open the artist
- [ ] Track rows with waveform; click on the playing track pauses
- [ ] "Crediti" lines for licences that need attribution
- [ ] States: skeleton, error with "Riprova", "Questo album non ha ancora brani pubblicati."

## Artist
- [ ] "Riproduci" (most played, else catalogue order)
- [ ] "Segui" / "Segui già"
- [ ] "Radio"
- [ ] Download all (only when there is no "Popolari" list)
- [ ] "Popolari": play, right click menu, import progress, "Mostra altri" / "Mostra meno"
- [ ] "Discografia": tabs "Tutto", "Album", "Singoli"; open a release; right click menu
- [ ] Server tracks: play, heart, download, menu
- [ ] Related artists: open, menu
- [ ] "Informazioni": track count and duration, your play count, licences; "Crediti"
- [ ] "Cerca altro di NAME" runs a search
- [ ] States: skeleton, error with "Riprova", official catalogue not answering, no tracks

## Playlist, liked songs, friend's playlist
- [ ] "Riproduci"; "Riproduci in ordine casuale"; download all
- [ ] Toggle "Playlist pubblica" / "Playlist privata" (locked when signed out: "Accedi per pubblicare")
- [ ] Owner name and avatar open the profile
- [ ] "Cambia immagine" on the cover: file picker, then preview (needs sign-in)
- [ ] Share link: prepares it if needed, then copies it
- [ ] Invite collaborators
- [ ] "Altro": playlist menu
- [ ] Track rows (album column when wide); click on the playing track pauses; menu can remove from this playlist
- [ ] Note on tracks still arriving from an import
- [ ] "Cerca brani" (empty playlist) and "Vai alla libreria" (deleted playlist)
- [ ] States: empty liked, empty playlist, empty public playlist, missing, public loading, public error with "Riprova"

## External playlist or release (not yet in the catalogue)
- [ ] "Riproduci"; "Salva nella libreria"; "Torna alla ricerca"
- [ ] Track rows: play from there, right click menu, prefetch, busy mark
- [ ] List of tracks "Non trovati nel catalogo" (link imports)
- [ ] States: skeleton, error with "Riprova", empty, explanation text per source, "N brani in arrivo nella coda". No download here

## Mix
- [ ] "Riproduci"; "Riproduci in ordine casuale"; download all
- [ ] "Salva come playlist"
- [ ] "Rigenera" the personal mixes
- [ ] Track rows: play or pause, heart, download, menu, links
- [ ] States: "Questo mix non c'è più" with "Vai alla Home"; empty mix save is an error notice

## News ("Novità")
- [ ] Followed artists shelf, or suggestions "Da cui iniziare": open artist
- [ ] Release rows "Da ascoltare" and "Uscite precedenti": click opens or plays; hover "Riproduci"
- [ ] Leaving the page marks everything as seen
- [ ] States: unread subline, skeleton, "Le novità non sono arrivate: riprova." with "Riprova", not following anyone, no releases with "Vai alla Home"

## DJ
- [ ] "Avvia il DJ" or Space; stop button or Space
- [ ] "Cambia set" (button or N)
- [ ] Mute the DJ voice (button or M)
- [ ] Request field "Chiedi al DJ" (focus with "/"), Enter or "Chiedi"
- [ ] Four suggestion chips send a request
- [ ] Six vibes "Auto", "Energia", "Notturno", "Classici", "Scoperta", "Focus" (click or 1-6; key hints on wide pages)
- [ ] Voices "Diego", "Isabella", "Giuseppe"
- [ ] "Prossimi nel set": click a track to play it, the playing one toggles
- [ ] "Salva come playlist" for the set
- [ ] Click a long spoken text to expand it
- [ ] States: paused, preparing, on air, request searching / playing / not found / failed, set error line, empty set notice

## Jam
- [ ] "Crea una jam", with an optional name (Enter)
- [ ] Join with a 6-character code ("Entra" or Enter); "Riprova" after a retryable failure
- [ ] Invitations: "Entra", "Ignora", right click menu
- [ ] Room: copy the code; member avatars with name tooltip; member list
- [ ] Invite friends: "Scegli" / "Scelto" selection, right click menu, "Invia l'invito"
- [ ] "Esci dalla jam"
- [ ] States: idle, connecting, open, error text from the server, already in a jam notice, friends signed out / loading / none; two columns when wide

## Friends
- [ ] Search people by username (Enter or "Cerca"); clearing the field clears results
- [ ] Person row: click opens profile, right click menu; live "Sta ascoltando" status
- [ ] "Aggiungi", "Accetta", "Rifiuta", "Ritira" buttons by relation
- [ ] Sections "Persone", "Richieste", "In attesa", "I tuoi amici" with counts; list refreshes on opening
- [ ] Signed out: "Accedi" opens sign-in
- [ ] No username: "Apri le impostazioni" opens Settings, Account
- [ ] States: searching, no match, search failed, loading, load error with "Riprova", no friends

## Profile (own and others)
- [ ] Name, username, friend count, avatar
- [ ] Own: "Modifica profilo"; "Il tuo Wrapped" (in season)
- [ ] Others: add friend, accept, withdraw, or unfriend with confirmation
- [ ] "Sta ascoltando" card: "Ascolta" plays that track
- [ ] "Artisti più ascoltati" (30 days) open the artist
- [ ] "Ascolti recenti": play or pause, like, download, menu
- [ ] "Playlist pubbliche": open
- [ ] "Amici in comune": open profile, right click menu
- [ ] States: skeleton, "Questa persona non esiste più" with "Vai agli amici", error with retry, private activity, no listens, paused

## Wrapped
- [ ] Nine full-window slides, 8 s each; sidebar and player hidden; soundtrack playlist starts unless muted
- [ ] Previous / next: click the left or right half, or Left/Right; segment bars jump
- [ ] Pause: button or Space; hovering the top controls also pauses
- [ ] Mute button
- [ ] Close: button or Esc
- [ ] "Inizia" on the first slide
- [ ] Top songs slide: click a song to play or pause it
- [ ] Summary: "Condividi il tuo Wrapped" saves a PNG (asks where), "Salva come playlist", "Riascolta"
- [ ] States: empty report (only close), empty single slides, saving, notices for success and errors, reduced motion stops auto-advance

## Downloads ("Scaricati")
- [ ] Count, total size, folder and quality
- [ ] "Riproduci" and shuffle all device tracks
- [ ] "Annulla tutto"
- [ ] "Apri cartella"
- [ ] "Controlla i file" (verify)
- [ ] "Rimuovi tutto"
- [ ] Running rows: "Annulla", progress; failed rows: "Riprova", "Togli dall'elenco"
- [ ] Device rows: play or pause; right click or "Altre azioni" for the menu; "Rimuovi dal dispositivo"; "Scarica di nuovo" for lost or changed files
- [ ] States: "Controllo dei file…", queued, "Preparazione…", percent, failed, missing, changed, empty with "Scopri il catalogo"

## Settings
- [ ] Seven categories with a summary line each; back to the list
- [ ] Appearance: style "Moonlit" / "AMOLED"
- [ ] Appearance: accent colour, 9 swatches
- [ ] Appearance: motion "Segui il sistema" / "Ridotto" / "Completo"
- [ ] Appearance: interface size automatic, 90, 100, 112, 125, 150 %
- [ ] Playback: listening quality "Lossless" / "Standard"
- [ ] Playback: autoplay similar tracks
- [ ] Playback: video clip in place of the cover
- [ ] Playback: sleep timer (off, 5, 15, 30, 45 min, 1 h, end of track)
- [ ] Sound: 10-band equaliser on/off, automatic mode, presets "Piatto", "Bassi", "Voce", "Rock", "Acustico"
- [ ] Sound: ten band sliders (-12 to +12 dB): drag, wheel, Up/Down; read-only in automatic mode
- [ ] Download: quality Lossless, AAC 256, 128, 64
- [ ] Download: "Apri cartella"; "Vai a Scaricati"
- [ ] Account: "Accedi" or "Esci"; admin mark
- [ ] Account: "Apri" own profile; username and display name, "Salva il profilo" or Enter
- [ ] Account: "Condividi cosa ascolti"
- [ ] System: close to tray
- [ ] System: Discord presence on/off with status line
- [ ] System: Discord application ID, "Usa", "Predefinito"
- [ ] System: server address, "Usa", "Predefinito"
- [ ] System: update check "Controlla ora", "Aggiorna ora", progress, "Apri cartella"
- [ ] System: read-only shortcut list
- [ ] About: version, author, licence
- [ ] States: account not configured / signed out / working / signed in; saving; Discord off, no ID, bad ID, connecting, not running, connected, rejected; update states

## Sign-in
- [ ] Tabs "Accedi" / "Crea un account"
- [ ] Sign in with email or username and password; sign up with email, optional username, password (8+)
- [ ] Email code step: 6 digits, "Conferma", "Indietro", "Invia di nuovo"
- [ ] GitHub, Google, Discord through the browser; "Annulla" while waiting
- [ ] Confirmation with "Continua" (leaves by itself after 1.6 s)
- [ ] States: busy, button disabled until valid, error pill (cleared by typing), login not configured; footer says accounts are optional

## Playlist dialogs
- [ ] New playlist (name pre-filled and selected, can carry a track)
- [ ] Rename; delete with confirmation; unfriend confirmation
- [ ] Import from a link (refusal messages; a video link is played instead; playlist cap)
- [ ] New cover: file picker, preview, size and format line, "Conferma" / "Riprova"; remove cover
- [ ] Collaboration: create or copy invite link, new link, "Sincronizza", remove a contributor, make public
- [ ] Join a collaboration ("Accetta")
- [ ] Enter confirms; Esc, "Annulla" or a click outside cancels (ignored while a cover uploads)
- [ ] States: reading a link, uploading, failed, no preview for the format, no invite yet, file unreadable or too large, no file picker

## Test states for checking screens
`--fixture`: catalog, catalog-dj, signin-form, signin-success, signin-code, signin-waiting, signin-error, signin-busy, social, social-own, social-private, social-empty, jam-invites, jam-connecting, jam-host, jam-guest, jam-error, update-offered, update-downloading, update-ready, update-error, update-check-failed, video-loading, video-ready, video-failed, catalog-video.

## Keyboard shortcuts
Plain letters and Space do not fire while typing in a field.

| Keys | Action | Where |
| :-- | :-- | :-- |
| Ctrl+K | Open Search and focus the field | everywhere |
| Ctrl+Q | Quit | everywhere |
| Tab, Shift+Tab | Next, previous control | everywhere |
| Space | Play / pause (DJ page: start or stop DJ; Wrapped: pause slides) | app |
| Ctrl+Right, Ctrl+Left | Next, previous track | app |
| Ctrl+S, Ctrl+R | Shuffle, repeat | app |
| Q, T | Queue panel, lyrics panel | app |
| F | Stage (from full-screen clip: back to stage) | app |
| V | Clip on, full screen, off | app, `video` build |
| Alt+Left, Alt+Right | Back, forward | app |
| Ctrl+, | Settings | app |
| Ctrl+=, Ctrl++, Ctrl+-, Ctrl+0 | Zoom in, out, automatic | app |
| Ctrl+B | Sidebar | app |
| F11 | Window full screen | app, also while typing |
| Ctrl+V | Open a link from the clipboard | app, outside fields |
| Esc | Skip intro, close menu, close floating panel, leave clip, stage, full screen | app, one layer per press |
| Esc / Enter | Cancel / confirm | dialogs |
| Enter, Esc, arrows, Shift+arrows, Home, End, Backspace, Delete, Ctrl+A/C/X/V | Submit, clear, edit | text fields |
| N, M, 1-6, / | New set, mute voice, vibe, request field | DJ page |
| Left, Right, Esc | Previous, next slide, close | Wrapped |
| Left, Right | Seek or volume by 2% | focused slider |
| Up, Down | EQ band | focused band |
| Left, Right | Widen, narrow by 16 dp | focused panel edge |

Media keys reach the app through the system media controls. There is no middle-click action and no drag and drop.

## Context menus
All close on Esc (track and page menus) or a click outside. Submenus open on click, beside the main menu.

Track menu: right click on a track row, queue row, player bar info, now-playing title; "Altro" buttons; right click on official-catalogue rows.
- [ ] "Riproduci"
- [ ] "Riproduci subito dopo"
- [ ] "Aggiungi alla coda" (after current and other hand-added tracks)
- [ ] "Avvia radio"
- [ ] "Salva nei brani che ti piacciono" / "Rimuovi dai brani che ti piacciono"
- [ ] "Aggiungi a una playlist": "Nuova playlist…", then every playlist (scrolls; notice says added or already there)
- [ ] "Togli da questa playlist" (opened from own playlist)
- [ ] "Vai all'artista"
- [ ] "Vai all'album" (if it has one)
- [ ] "Segui l'artista" / "Smetti di seguire"
- [ ] "Escludi dal profilo dei gusti" / "Includi nel profilo dei gusti"
- [ ] "Copia titolo e artista"
- [ ] "Scarica · QUALITY" (downloadable, not saved, not in progress)
- [ ] "Scarica in…": four qualities, default one ticked (same condition)
- [ ] "Rimuovi dai download" (track in the index)

Page item menus (right click; sidebar library rows and News rows have none).
- [ ] Catalogue artist: "Apri artista"; "Segui" / "Smetti di seguire"; "Copia nome artista"
- [ ] Official artist: "Apri artista"; "Copia nome artista"
- [ ] Catalogue album: "Apri album"; "Salva nella libreria" / "Rimuovi dalla libreria"; "Copia titolo"
- [ ] Official release: "Apri album" or "Apri playlist"; "Copia titolo"
- [ ] Own playlist (also the page's "Altro"): "Apri playlist" (hidden on its page); "Cambia immagine…"; "Rimuovi immagine" (if it has one); "Rinomina"; exclude/include in taste profile; "Elimina la playlist"; "Copia titolo"
- [ ] Liked songs: "Apri playlist"; "Copia titolo"
- [ ] Personal mix: "Apri mix"; "Riproduci"; "Riproduci in ordine casuale"; "Salva come playlist"

People menus (right click on a person).
- [ ] Friends page: "Apri profilo"; "Ascolta «title»" (when playing); "Invita nella jam" (friends); "Copia nome utente"; add / accept / withdraw / "Rimuovi dagli amici" by relation; "Rifiuta la richiesta" (incoming)
- [ ] Jam invitation: "Apri profilo"; "Copia nome utente"; "Entra"; "Ignora"
- [ ] Jam friend: "Apri profilo"; "Copia nome utente"; "Scegli" / "Togli dalla selezione"; "Invita nella jam"
- [ ] Mutual friend on a profile: "Apri profilo"; "Invita nella jam"; "Copia nome utente"

## Oddities found
Paths are under `desktop/src/` unless they start with `core/`. Each was checked in the code, not on a running app.

1. Sidebar edge drag is unreachable: `resizable` is always false and `sidebar.drag` is never set (`app/sidebar.rs:134`, `app/sidebar.rs:308`, `app/mod.rs:1434`, `app/mod.rs:3566`). The width is always the fixed one.
2. The queue cannot be reordered on desktop: the core has `Move` (`core/src/state/playback.rs:245`), no desktop screen sends it; only the fixtures handle it (`fixtures/catalog.rs:967`).
3. The empty queue says to search a track and press Enter to listen, but Enter in the search field only searches (`app/queue_panel.rs:231`, `app/mod.rs:611`).
4. The close button's tooltip shows "Ctrl Q", but Ctrl+Q quits while the button hides to the tray by default (`titlebar.rs:528`, `life.rs:129`).
5. Sidebar counts for Downloads and News are computed but never drawn: neither entry is in the list (`app/sidebar.rs:724`, `app/sidebar.rs:833`).
6. The title bar is handed the search field and the sidebar toggle and discards both (`titlebar.rs:471`).
7. "Rimuovi dagli amici" acts at once from the Friends menu but asks first on the profile (`app/friends_page.rs:430`, `app/profile_page.rs:591`).
8. The shortcut list in Settings leaves out F11, V and Ctrl+V, among others (`app/settings_page.rs:166`, `actions.rs:79`, `actions.rs:81`, `actions.rs:84`).
9. Queue rows lack the double-click guard the other rows have, so a double click starts the track twice (`app/queue_panel.rs:248`, `app/track_list.rs:349`).
10. The tray's play entry reads "Play" in an Italian menu (`tray/mod.rs:59`).
11. On the DJ page Space starts or stops the DJ instead of pausing; intended by its tooltip, but unlike elsewhere (`app/dj_page.rs:309`, `app/dj_page.rs:776`).
12. Duplicate: playlist rename and delete are both row hover buttons and menu entries (`app/library_page.rs:450`, `app/library_page.rs:462`).

## Steps today
Start: Home, expanded sidebar, wide window. One step is a click (left or right), a shortcut key press, one typing action or one drag. Scrolling and hovering are not counted.

| Path | Default | Shortest |
| :-- | :-- | :-- |
| Search a song and play it | 3 | 3 |
| Add the playing song to an existing playlist | 3 | 3 |
| Move a song in the queue | not possible (workaround 4) | workaround 4, or 3 with the queue open |
| Download an album | 2 | 2 |
| Start the DJ | 1 | 1 |

- Search and play. Default: click "Cerca" (`app/sidebar.rs:738`), type, click the song row (`app/track_list.rs:349`). Shortcut: Ctrl+K (`actions.rs:52`), type, click. Enter does not play (`app/mod.rs:611`). If the best match is the song, its card is one click too (`app/search_page.rs:1552`). The field is not selected on focus, so an old query costs one more step.
- Add to playlist. Right click the track info in the bar (`app/player_bar.rs:723`), click "Aggiungi a una playlist" (`app/mod.rs:2206`), click the playlist (`app/mod.rs:2322`). "Altro" in the now-playing panel is also 3 (`app/now_panel.rs:366`). No shortcut.
- Move in the queue. No drag, key or menu entry moves a row. Workaround, only to the next position: Q or the queue button, right click the row, "Riproduci subito dopo" (adds a copy, `core/src/player/queue.rs:177`), then the X on the original (`components/queue_row.rs:128`). The pointer passing over the row to reveal the X is not counted.
- Download an album. Click the album on Home or its saved row in the sidebar, click "Scarica tutto" (`app/album_page.rs:395`). No shortcut and no download entry in the album menu (`app/mod.rs:1955`). An album found by search takes 4 (Cerca or Ctrl+K, type, open, download). Official releases not yet in the catalogue have no download (`app/source_page.rs`).
- Start the DJ. Click "Avvia DJ" on the Home DJ card (`app/home_page.rs:1663`); the card usually needs scrolling. Without scrolling: click "DJ" in the sidebar, then Space or "Avvia il DJ", 2 steps (`app/dj_page.rs:776`).
