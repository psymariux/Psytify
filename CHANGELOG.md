# Changelog

All notable changes are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.1.0] - 2026-12-30

### Added
- **Thirty equalizer styles** (desktop and Android): the twenty-two of Apple's players and eight more (Metal, Techno, Trap, Reggaeton, Reggae, Lo-fi, Cinema, Notte). On the desktop they are all in view, one press each; choosing one turns the equalizer on and Automatico off.

### Fixed
- **The equalizer no longer makes music quieter or muddier**: neighbouring bands piled up (a style at +6 dB played at +7) and the whole song was lowered by that peak. The curve is now the one the sliders show, the loudness stays about the same, and a look-ahead limiter keeps peaks from clipping.
- **«Automatico» no longer reshapes every song**: it aimed at an almost flat spectrum, far from how records are made. It now compares each track with the average spectrum of commercial recordings, over twelve seconds instead of five, corrects only what stands well outside it and glides the change in.
- **Spotify source**: searching and reading your library works again when Spotify changes its web player: the new hashes are read from it and the request is retried.
- **Spotify songs with titles in another alphabet** (Japanese, Korean, Chinese, Cyrillic) are now found when the server's catalogue has them under a romanised or English title.
- **Connecting Spotify and «Most played»** no longer hit Spotify's permanent rate limit: the profile and the top tracks are read the way the web player reads them.

## [1.0.0] - 2026-12-29

### Added
- **«Meridiana»** (desktop): a new interface where records lie on a table under one hard sun. Porcelain by day, warm black lacquer by night, black for OLED; ten colour worlds chosen from the cover and used only on things; albums are sleeves with their record, playlists crates, artists large records. Titles are in Gabarito.
- **Full screen with three faces** (desktop): the turntable, the music video over the whole window, or a 3D scene.
- **Your Spotify library** (desktop, optional): playlists, saved albums, liked and most played songs, read only. Search takes its catalogue from Spotify by default, or from the server. The audio always comes from your server.
- **A sound when you press something** (desktop and Android): the «Stile 1» click of PsyStream, mixed over the music. On by default; «Suono dei pulsanti» in Settings turns it off.

### Fixed
- **Your most played song no longer starts on its own** (desktop, since 0.8.6): the Wrapped page listened for updates from startup and started its soundtrack even when it had never been opened, replacing the queue. It now starts only when you open it, and never over what is playing.
- **Pressing another song while one is still opening** now plays the new one (search, Archive and pasted links, on desktop and Android); before, the press was ignored. The earlier song is kept, and pressing it again does not ask the server twice.

### Changed
- **The Home shows your music**, not what other users of the server imported: a new listener starts from their country's chart, the DJ and the catalogue's playlists; mixes use only your own artists.
- **Search is one list**, with the song you asked for first; karaoke and tributes stay out unless you ask for them.
- **A song no source has** is faded in the lists and skipped, with a notice.
- **A new logo and DJ**: Kaki, the persimmon in headphones, is the app icon, the tray and title bar mark, the opening animation and the Android launcher, with a new wordmark in Gabarito; the DJ is redrawn in the same flat style.

## [0.9.0] - 2026-12-24

### Added
- **Chiedi al DJ**: ask the DJ for a genre, an artist, a period or a mood in your own words («Rock anni 80», «Jazz per la sera»); it looks in your library, on the server and in the official catalogue, and plays the set it finds. On desktop and Android.
- **The DJ has a face**: a persimmon with headphones that opens its mouth only while the voice is really speaking, and its own page in the sidebar.
- **Il solco** (desktop): the seek line takes the shape of the song, measured from its own sound while it plays or downloads, and kept for next time. Album pages show it beside the songs you have heard.

### Changed
- **A cleaner interface** (desktop): one dark page on a graphite window (black in AMOLED), one kaki accent. The Home, album, artist, playlist, mix and DJ pages open with the whole cover in the corner and its light falling on the page.
- **Full screen** (desktop): the cover fills the height beside large lyrics, and its light follows the bass.
- **Motion** (desktop): covers zoom and offer play under the pointer, the sidebar pill glides, pages and carousels slide in, a new track dissolves its cover, and the playing bars and the DJ follow the real sound. All of it stops with reduced motion.
- **Home**: a greeting for the time of day, a feature with its whole cover, and what you were listening to as quick tiles, and three requests to the DJ one click away.
- **Library**: opens as a grid of covers, with the list one click away.
- **Search**: the best result is a large card with its action always visible.
- **DJ**, **Jam** and **Friends** have a card with the persimmon instead of an empty page.
- **Icons**: Phosphor on desktop and Android. The default accent is kaki `#FF8552`.
- **Captions** are in sentence case instead of small capitals, on desktop and phones; track numbers have no leading zero.
- **Playlist page**: image, name, tastes and delete moved into «Altro», so the actions stay on one line.

### Fixed
- **Autoplay** no longer brings your downloaded songs back whenever the server has nothing new to add: with a single download it was that one song, again and again. They stand in only when the server cannot be reached.
- **Player bar** (desktop): the buttons beside the clip button no longer jump from one song to the next.
- **Home** (desktop): «Pausa» no longer flips back to «Riproduci» while a song is loading.
- **Less memory** (Linux): freed songs and covers go back to the system instead of piling up, and OpenGL is no longer loaded beside Vulkan on machines with an integrated GPU next to an NVIDIA one. After eight songs: about 210 MB of resident memory instead of 350. A full-screen video clip takes a little more processor (about 31% of a core instead of 27%).
- **Chiedi al DJ**: a catalogue playlist that does not open no longer ends the request, a busy catalogue is asked once more, and songs of a decade are kept when the server only knows the date of a reissue.
- **Playback**: a track that does not open or stops halfway is retried, then tried at another quality and looked up again in the catalogue; only if everything fails is it skipped, with a notice, and the queue goes on.
- **DJ**: the time of day it speaks of is the local one, and a set no longer repeats the same artist in a row when it can avoid it.
- **Sign-in**: the label of a disabled button was invisible.
- **Home without network**: the error line no longer touches the cards under it.

## [0.8.9] - 2026-12-20

### Fixed
- **Desktop track menu**: laid out the main menu and Playlists/Qualities side panels as one popup so side panels snap cleanly without overlapping the main menu; assigned distinct panel IDs, fixed row scrolling on shorter viewports, added `clamp_side_offset` to keep side panels inside the window height, and wired menu download/choice notices through `locale::S`.
- **Desktop UI**: restored the fullscreen video exit button (`stage-full-exit`), aligned the Library DJ row with «Brani che ti piacciono», refined Search Explore heading hierarchy and genre title weight, labelled external share-site playlists as unverified («Link condiviso, non verificata»), and clamped the Wrapped summary button width for clean padding on compact windows.
- **Wrapped year**: report now uses `ServerWrapped.year` with fallback to the local season.
- **Own-playlist deep links**: `/p/<handle>/<slug>` now resolves the bound local copy so desktop and Android open your own playlists editable instead of read-only.
- **Share & visibility flows**: busy playlists now emit a notice on `Share` and `SetPublic`, already-named playlists immediately return their share link, and mobile prepares a slug for unnamed owned playlists instead of copying raw UUIDs.
- **Profile freshness & restore cleanup**: `user_page` requests now carry tickets so stale slow responses cannot overwrite newer cached profiles, and session-restore errors clear profile caches and tickets.
- **Search & tests**: stopped `broaden_search` from splitting band names on `" and "`, and fixed the flaky locale test by reading texts per locale without mutating the process-global locale.

### Security
- **Share links & Worker hardening**: extended playlist slug suffixes from 6 to 16 characters (~80 bits), moved the `psytify-share` Worker to custom domain `sharemusic.psymariux.dev`, enforced bearer auth before D1 lookup on `PATCH /p/<handle>/<slug>` to remove a slug-existence oracle, made `updated_at`/`addedAt` monotonically increasing (CAS-safe) with duplicate checks before `MAX_TRACKS`, preserved `cover_url` on republish, rejected non-boolean `public` flags, embedded URL credentials, and whitespace-padded path segments, normalized UUIDs to lowercase, URL-encoded profile JSON paths, and fixed `allocateSlug` collision fallback truncation.

## [0.8.8] - 2026-12-17

### Added
- **i18n**: Italian and English locale infrastructure with atomic global, 80+ string keys, nav and menu labels wired through `locale::t()`.
- **Share links with playlist slug**: share URLs now show the playlist name instead of a UUID (e.g. `notti-d-estate-k7qxm3`).
- **Public playlists on profile**: playlists can be toggled public and appear on the user's profile page.
- **DJ in Library**: the interactive DJ moved into the Library section with its own branded identity and accent icon.
- **Wrapped yearly schedule**: Wrapped now runs Nov 28 – Jan 15, with smoother slide transitions, animated number counters and a share button.
- **Side popup pickers**: playlist and quality pickers in the track menu appear as side popups instead of replacing the main menu.
- **Broader video clip discovery**: wider matching for M/V, Music Film, Official Visualizer, relaxed duration tolerance for trusted channels.

### Changed
- **Explore before Search**: the genre exploration section now appears above search results.
- **Genre cards redesigned**: full-bleed background images with genre name and description overlaid, Spotify-style.
- **Titlebar**: removed the info button, swapped settings and notifications order.
- **Adaptive menu height**: context menus now cap at 80% of the window height.
- **Removed fullscreen video button** and F11 shortcut hint from settings.

### Performance
- Artist page cache 40→80, album page cache 24→48, stale time 90s→300s.
- Search debounce 300ms→180ms.
- Profile caching: 8 recent profiles with 300s TTL.
- Library album cache 100→200, stale refresh 24h→48h.

## [0.8.7] - 2026-12-16

### Added
- Phone: the DJ, as a full-screen stage with live captions, vibes, voices and the next tracks of the set, and the Wrapped story with nine slides, progress bars, tap to move and hold to pause. Both are reachable from the Home and the Profile.
- Phone: «Creati per te» on the Home, built from the personal mixes, and a page for each mix with play, shuffle, download and save as playlist.
- **Connect**: on the same Wi-Fi, see your other Psytify devices and control one from another, or move playback to it at the same track and second, like Spotify Connect. Signed in, only devices on your own account can connect; signed out, the target shows a one-time 6-digit PIN. On desktop the Connect button sits on the player bar; on the phone it is in the full player and the mini player.
- **Share and collaborate**: «Condividi» copies a `sharemusic.psymariux.dev` link to a playlist, and «Invita collaboratori» creates an invite link so friends can add and remove tracks. On Android a shared link opens Psytify directly; on a computer the page hands over to the app at once, and a link pasted into *Cerca* opens inside the app. An invite is accepted only inside the app, after you confirm it.
- **Escludi dal profilo dei gusti**, from the menu of a track or a playlist (right click on desktop, long press on the phone): excluded music still plays, but no longer shapes your mixes, the DJ, the Home, radio or your Wrapped.
- Equaliser **Automatico**: with the equaliser on, Psytify measures the start of each track and sets the ten bands for it, within ±6 dB. Your own curve comes back when you turn it off.
- Playlists can be **public or private**, from the pill under the title, and the header shows the owner, the number of tracks and the length.
- Desktop: drag the left edge of the *In riproduzione* panel to make it narrower or wider (double click to reset); the width is remembered.
- The DJ has its own icon.

### Changed
- «Aggiungi alla coda» plays the track right after the current one, before the rest of the album or playlist; tracks added one after the other play in that order, on desktop and phone.
- DJ: the song waits in silence while the DJ speaks and starts as soon as the voice ends. The next set's voice is prepared during the last track of a set, the voice request gives up sooner, and the music never waits more than a few seconds.
- DJ: new spoken lines, shorter and more natural, varied at every set, with a personality for each voice and track and artist names cleaned up before they are read.
- Desktop: mix cards and the mix page take the colour of the mix's artwork, the Wrapped slides are larger, on a colour field from the year's covers, with entry motion and big ranked lists, and the DJ and Wrapped cards on the Home are proper promo cards.
- *Cerca*: the genre and mood tiles show a real cover for each genre and take its colour, and the Spotify and YouTube link cards carry their logos. Pasted Spotify and YouTube links are recognised better, and short words no longer match unrelated words by a typo («rock» does not find «lock»).
- Discord: «Ascolta dallo stesso punto» opens a page on `sharemusic.psymariux.dev` that hands over to Psytify at the same second, so it works for your friends, next to «Scarica Psytify».
- Every interface icon now comes from the same Lucide family.
- Desktop: the *In riproduzione* panel floats over the page again when the window is too narrow, and the Queue and Lyrics never squeeze their tabs.
- Less work while music plays: the listening-time save every 15 seconds no longer rebuilds the mixes and Wrapped (about 0.65 ms to under 1 µs on a large library) or the Home and open pages, and the desktop player redraws at most five times a second while nothing moves.

### Fixed
- Covers no longer flicker on screens with many of them: the desktop never evicts a cover it is still drawing, and the phone keeps far more covers in memory.
- Phone: long lists keep their rows while the page updates (a new track, a like, a download) instead of emptying and refilling them.
- Phone: the mixes no longer disappear without listening history, offline or when the server does not answer.
- Desktop: *Novità* no longer floats its empty messages in the middle of the page or clips round artist cards at the edge.
- Phone: a friend's public playlist no longer shows a menu that does nothing.

## [0.8.6] - 2026-12-15

### Added

- Desktop: **Psytify Wrapped 2026**, a full-screen story in nine slides: the minutes you listened, the part of the day you listen most, your top artist and top five artists, your top song and top five songs, your listening aura, and a summary card. The bars at the top fill as the story moves on. Click either half to go back or forward, or use the arrow keys, Space and Esc. From the summary you can save your top songs as a playlist, export the card as an image, or start again. Open it from the Home or from your profile.
- Desktop: the **DJ**. It picks the next tracks for you and introduces them in an Italian voice (Diego, Isabella or Giuseppe), lowering the music while it speaks. Its page is a stage: the track on air, the DJ's words as live subtitles, and the upcoming tracks of the set. Choose a vibe (Auto, Energia, Notturno, Classici, Scoperta, Focus), change set, or mute the voice. Keys: Space, N, M and 1–6.
- Desktop: **personal mixes on the Home**. *Creati per te* sits right under *Riprendi*: Daily Mixes, Scoperta, Energia, Notturno, Classici and artist mixes, each with its own cover. A mix opens as a page where you can play, shuffle, download or save it as a playlist.
- Cancel a download while it runs, or remove tracks already downloaded: one at a time from the track's icon, by album or playlist from its header, or all at once from *Scaricati*.
- Discord shows more while you listen: the audio quality, the DJ or a Jam, and a button *Ascolta dallo stesso punto* that opens Psytify on the same track at the same second.
- *Cerca*: a *Lossless* filter, genres and moods to explore, and recent searches you can clear, on desktop and phones.

### Changed

- Desktop: the profile, notifications, info and settings moved to the top right of the window, and the sidebar keeps only navigation and the library.
- Desktop: the cover and music video in the *In riproduzione* panel are larger.
- Profile: your top artists are shown as round portraits with their rank, and *Ascolti recenti* no longer repeats the same track.
- *Informazioni*: the credits show only the author and the licence.

### Fixed

- Desktop builds with test data no longer warn about a video helper used only when video is built in.

## [0.8.5] - 2026-12-14

### Fixed

- Android and iPhone: signing in with Discord, Google or GitHub ended with *Non riesco a raggiungere il servizio di accesso*. The browser hands the sign-in back while Psytify is still behind it, where the phone can hold the app's network back; the app asked Clerk once at that moment and gave up. It now keeps trying every two seconds for up to a minute and a half, so the sign-in completes as soon as Psytify is in front again.

## [0.8.4] - 2026-12-14

### Fixed

- Android: the Discord logo on the sign-in screen was drawn broken. Its outline packs arc flags together (`0 00-.0785`), which Android's vector parser reads as one number; the generator now writes them apart.
- The page the browser shows after signing in with Discord, Google or GitHub was redesigned in Psytify's own colours, and it no longer says *Accesso completato* when the sign-in was cancelled or refused: it says *Accesso annullato*.

## [0.8.3] - 2026-12-14

### Added

- Updates install themselves. On Windows the downloaded Setup runs silently, closes the app and opens the new version once; on Linux the new build replaces the old one in a single atomic step (licences, version file and icons follow when the app came from `install.sh`) and the app restarts after the old process has exited; on Android the system installer opens by itself as soon as the package is ready; on iOS the unsigned package is handed to AltStore or SideStore through the share sheet, since an unsigned app cannot be installed silently. If anything fails, the update banner comes back with a retry and the installed app keeps working. This applies from 0.8.3 on: moving from 0.8.2 to 0.8.3 is still done by hand once.
- Desktop: the right button opens quick actions on artists, albums and playlists too, in *Cerca*, *Home*, *Libreria* and on artist pages.

### Changed

- *Cerca* was redesigned: filter chips (*Tutto*, *Brani*, *Artisti*, *Album*, *Playlist*), a large *Risultato migliore* card next to the first songs, then shelves of artists with round photos and of albums and playlists with their covers, instead of one narrow list.
- The music video starts by itself: as the cover of the *In riproduzione* panel, and full screen when the stage opens. Turning it off (the Cover/Video switch, V, or *Testo e copertina* on the full-screen video) keeps it off until it is asked for again.
- Importing a Spotify playlist is much faster: the server looks up every track already in the catalogue in one database query, resolves the rest sixteen at a time with a shared cache and duplicate removal, and paces its calls to stay under the catalogue provider's limit.

### Fixed

- Windows: music videos did not play for anyone. Media Foundation was handed the signed stream address directly; the clip is now downloaded to a temporary file on a background thread and played from there, with a fallback to the native resolution, and the file is removed afterwards (stale ones are cleaned at the next start).
- "Too many requests" errors: the server counted every listener behind Cloudflare as a single address and allowed 120 requests a minute. It now counts each listener on their own, over a sliding window, with higher limits. The app also waits as the server asks (`Retry-After`) instead of retrying at once, and no longer refreshes friends, videos and other sources in bursts.
- Updates are only installed when the package matches the release's `SHA256SUMS.txt`; a missing or different checksum stops the update.

## [0.8.2] - 2026-12-14

### Added

- Official-catalogue results are prepared ahead of a press: when the pointer rests on a row for a quarter of a second, the server starts resolving it, so the click plays at once instead of after several seconds.
- Music videos are prepared for the playing track and the next two whenever videos are on, also for tracks the server had not marked as having one; the 720p version replaces the 360p one as soon as it is ready.
- Desktop: the right button opens a row's menu where the click was, on every track row, in *Scaricati*, in *Coda*, on the playing track in the bar and *In riproduzione*, and on official-catalogue and other-source results (as soon as the server has resolved them), with «Riproduci» and «Salva nei brani che ti piacciono» / «Rimuovi dai brani che ti piacciono» added to the grouped menu. On *Amici*, on mutual friends in a profile, and on invitations and friends in *Jam* it opens quick actions for a person (open the profile, listen to what a friend is playing, invite to the jam, copy the username with a confirmation notice, and the row's friendship or jam action; Escape closes it).

### Changed

- A single click anywhere on a track or result row plays it (it used to take a double click). Enter still plays; a double click starts the track once.
- The seek line in the *In riproduzione* panel and in the player bar is a classic straight line with a round thumb instead of the wave.
- New releases follow the listener's taste: followed artists first, then the artists played most (recent plays count more), then artists featured on those tracks; a very popular artist never played no longer leads, one artist cannot fill the first shelf, and the lead release changes every day.
- Tracks imported from YouTube and Deezer can be saved offline: «Scarica tutto» shows again on playlists, liked songs and albums, with the download on each row and in the menu.

### Fixed

- Linux: no sound on systems without the ALSA bridge to PipeWire. The app played to the first sound card (often the graphics card's HDMI port) and ignored the default output; it now goes through the sound server and follows the default output, Bluetooth headphones included.
- Synced lyrics lit up about a third of a second before the voice: the clock behind the lyrics and the seek line followed the audio read by the player, not the audio heard. It now subtracts the output's latency as the sound card reports it (271 ms measured on Bluetooth headphones), so lines change with the singer.
- Music videos reported as not found while the server was still preparing them: such replies are now read correctly and retried until the video is ready; a track without a video keeps its cover with no error.

## [0.8.1] - 2026-12-13

### Changed

- Desktop *In riproduzione* panel: the equaliser and the «IN RIPRODUZIONE» label are gone from its top bar (only «NON RIPRODUCIBILE» is shown, when a track cannot play), and the wavy line beside it is now a straight, faint hairline that fades at both ends.
- Each release's notes start with a table of every download, the unsigned iPhone `.ipa` included.

### Fixed

- The release build now stops when the tag does not match the app's version. Version 0.8.0 was tagged before its version bump, so its apps reported 0.7.0 and its Arch package was named `psytify-0.7.0-1`.

## [0.8.0] - 2026-12-13

### Added

- Linux install script for any distribution: `curl -fsSL https://raw.githubusercontent.com/psymariux/Psytify/main/install.sh | bash` installs the latest release for the current user, without sudo. It puts the app in `~/.local/share/psytify` and the `psytify` command in `~/.local/bin`, with the icon and an application-menu entry. It refuses any archive that does not match the release's `SHA256SUMS.txt`. It reports missing system libraries with the exact `xbps-install`, `apt`, `pacman`, `dnf` or `zypper` command, and warns clearly on musl systems. `--version vX.Y.Z` picks a release, running it again upgrades, and `--uninstall` removes it (settings are kept).
- Windows Setup installer (`Psytify-Setup-vX.Y.Z-x64.exe`, Inno Setup). It installs per user without administrator rights, adds a Start Menu entry and an optional Desktop shortcut, and registers an uninstaller in *Settings → Apps*. Newer versions install over the old one.
- A draft Void Linux template for `xbps-src` (`packaging/void/template`).

### Changed

- The Linux release is now `psytify-vX.Y.Z-linux-x86_64.tar.gz` (binary, desktop entry, icons, licences), built on Ubuntu 22.04 so it needs only glibc 2.35. It runs on Void Linux (glibc), Debian 12, Ubuntu 22.04 and later instead of failing with `GLIBC_2.xx not found`.
- The checksum file of each release is now `SHA256SUMS.txt` and covers every file of the release.
- The in-app updater downloads the new Linux archive and the Windows Setup.

### Removed

- The Linux AppImage and the portable Windows `.exe` are no longer published.

## [0.7.0] - 2026-12-11

### Added

- iPhone app (first version): a native SwiftUI app on the same Rust core, in the Moonlit look, with Home, Cerca, Libreria (album, artist and playlist pages), Profilo sign-in, a mini player over the system tab bar, a full player sheet and lock-screen controls. Each release now carries it among its downloads as an unsigned IPA (`psytify-vX.Y.Z-ios-unsigned.ipa`) to sideload with AltStore or Sideloadly (`ios-app/README.md`).
- Custom playlist covers on desktop and Android: pick any common image (PNG, JPEG, WebP, GIF and more), see a preview, then set, replace or remove it from the playlist page. The server checks the real file type, converts it to WebP and resizes it; the cover shows in the sidebar, the library and the playlist page. Without one, the playlist keeps its collage.

### Changed

- Music video in the cover's place, on desktop and Android: when the track has an official music video (or a concert video, or another relevant music video) the video plays where the cover is, and the lyrics stay where they are. In the player the clip takes the cover's slot, whole in its square with round corners, and a small Cover / Video switch sits on it; on the full-screen lyrics the clip plays full-bleed behind the lyrics, under the same darkening as the cover. Until its first frame the cover shows, and on an error or an unsuitable video the cover stays. Lyric videos, visualizers and audio uploads are never shown; official first, then live, then other music videos. The new setting «Videoclip al posto della copertina» (Settings, Riproduzione, on by default) turns it off, and then no video is searched, loaded or decoded at all. The clip is always muted and follows the track's own audio (D-027).
- Desktop: the bottom player bar is back and always on screen, restyled: cover, title and heart on the left; shuffle, previous, a dark play pill, next and repeat over the wave seek line with its times in the centre; lyrics, queue, stage and a volume icon (which mutes) with its line on the right. It sits under the sidebar, the page, the right panel and the stage, and gives way gracefully in narrow windows. The Now deck and the stage no longer repeat its transport and volume.
- The progress line moves with the audio instead of in quarter-second steps, eases away the small jumps when the player re-syncs, stays on the target of a seek until the player answers, and stops when playback pauses. «Completo» is now the default for «Riduci il movimento» on desktop and Android; saved choices are kept.
- New opening animation on desktop and Android, built on the Kiku mark: on desktop the mark draws in (headphones, fringe, then the closed eye) with the wordmark under it, then glides into the title bar while the interface lifts in behind it; on the phone the system splash hands off to the same mark, which lifts as the wordmark wipes in, then glides into the top bar. It plays only at start, never waits for the library, ends at a tap or a key, and under reduced motion is a short fade of the mark.
- New releases come from the server's list of real new releases (`/v1/releases/new`), merged with the recent tracks and shown once: the artists you follow first, then the ones you play most, then the most popular, then the newest. Releases known only to the official catalogue open on its album page and play from the Home. With nothing new, the Home hero reads «Scelto per te».
- Android: the navigation bar is the standard one, without the crescent, and stays put while scrolling; the full-screen lyrics foot (play, heart and the rest) is aligned on every width.

### Fixed

- «Nuova uscita» is now decided from the album's original release date, never from the day it entered the catalogue: a record from the 80s or 90s that was just indexed, a remaster, a deluxe edition or an anniversary reissue is no longer called new. A release is new only with a valid release date, precise to the day, from the last eight weeks (two days ahead at most); with a missing, malformed, coarse or conflicting date there is no label. The date next to the label is the original release date. «Novità» counts only releases that are really new. The backend contract (`released_on`, `original_released_on` on tracks) is in `docs/BACKEND.md`.
- Downloads: an HTML or empty page served in place of a song is refused instead of saved as a broken file; song titles keep their own alphabet in the file name (Japanese and accented titles no longer all become «track»), and names Windows reserves (`Aux`, `Nul`, `Com1`…) are made safe; temporary files left by a killed download are swept on the next run; a download waiting for a prepared version honours `retry_after_secs` in the reply body. An end-to-end test now downloads a song, an album and a playlist with duplicates and failures against a local server.
- Android sign-in: «Accedi a Psytify» and the Profile tab always show the sign-in form (they used to land on Settings › Suono after Settings had been opened from the Home); Settings open on the current tab and Back returns there. The form scrolls clear of the mini player, the bar and the keyboard, so «Accedi» and the GitHub, Google and Discord buttons can always be tapped; their labels are never cut, and errors are shown in Italian.
- Home: the hero title no longer runs over the cover, and long titles step down in size; the «Brani che ti piacciono» collage stays inside its tile.
- The app icon: the Windows executable now carries the Kiku icon (window, taskbar and Explorer), and the tray icon on Linux and Windows is the Kiku drawing instead of the old one.

## [0.6.0] - 2026-12-10

### Changed

- New look, "Moonlit", on desktop and Android: airy pages with soft rounded shapes instead of tables, hairlines and numbered headings, a large cover and title at the top of Home, album, artist and playlist pages, and a calm Settings. No glows, halos or coloured shadows anywhere.
- The player is a flat stage: the cover stands alone, followed by title, a wave seek line and a round transport with a dark play pill and light skip buttons. The lyrics come right after the controls, keep the current line bright, and open in large with the expand button or a click; "Dopo" is a slim line underneath that opens the queue.
- Full-screen lyrics: the cover fills the window, darkened, with large lyrics whose past lines dim and upcoming lines fade; title, seek line and controls sit at the bottom left, with a small toolbar and lyrics and zoom buttons. Android has a two-column landscape layout.
- Desktop: the full-width bottom bar is replaced by the side stage, or a floating capsule when the window is narrow or the panel is closed. The sidebar is redesigned: a soft highlight for the open page, a readable library with filter pills and two-line rows, and account, notifications and settings at its foot.
- Android: the mini player is a floating card above the navigation, the active tab is marked with a small crescent, and the sign-in form is centred.
- The heart is no longer pink: it uses the text colour, filled when liked.
- New releases are marked with a small dot and the word «NUOVO»; the Jam code is set in Geist Mono.
- New logo, "Kiku": headphones over a ribbon fringe with a swallowtail and a closed, listening eye, in one colour. It replaces the lava-lamp P in the title bar, intro, sign-in and About, on the desktop and Android app icons, the launcher, the status bar icon and the README art. The old mark is archived in `design/assets/brand/directions/`.
- Icons are now Lucide on desktop and Android: one thin, even stroke, with filled shapes only for active states (favourite, star, playback controls). Generated from one table by `design/tools/icons.py`, so both apps use the same drawing for each name.
- The Psytify mark inside the app is drawn in one colour (the text colour) in the title bar, intro, sign-in and About.
- The Liquid Glass style is removed on desktop and Android: Settings › Aspetto › Stile offers Moonlit (the default, the soft-black identity, formerly labelled Material) and AMOLED. A saved Liquid Glass reads as Moonlit.
- The "Dalla copertina" accent is removed from Settings on desktop and Android, and a saved one reads as Psytify. Artwork no longer colours the shell, lists, headers or Settings; its colour stays for the stage and the expanded player.

## [0.5.0] - 2026-12-08

### Changed

- New visual identity, "Contemporary Japanese Music Design": a quiet near-black palette with one restrained warm accent (`#B5A08A`), on desktop and Android. The new "Psytify" colour is the first choice in Settings › Aspetto › Colore and the default; colour from the artwork is still available there. If you never picked a colour, the app now uses Psytify instead of the cover colour.
- The interface is set in Geist, with Geist Mono for times, metadata and codes (Poppins and Space Mono retired from the UI).
- Favourite, error, overlay, shimmer and lyric colours retuned to the new palette.
- README banner and preview redrawn.

### Added

- Design documentation: the Design Constitution, token reference, decision log and restyle plan (`docs/design/`).

## [0.4.3] - 2026-12-02

### Fixed

- A single track no longer loops forever: repeat is no longer restored at startup, and playing one track clears "repeat all".
- Fullscreen can always be left: F11 toggles real fullscreen, Esc steps back from video to stage to window, the title-bar button restores a maximised or fullscreen window, double-click on the title bar works, and keyboard focus is no longer lost.

### Added

- Autoplay fills the queue ahead with similar tracks (shown in "Prossimo", with no duplicates or recent tracks, and downloaded tracks when offline).
- Play a YouTube video by pasting its link (desktop Search, Ctrl+V outside text fields, the import dialog; Android Search, import dialog, and sharing a link to the app).

## [0.4.2] - 2026-12-02

### Fixed

- Android: opening Profilo no longer crashes in the Liquid Glass style.
- The side panel no longer covers the page in narrow windows (it floats over a veil when the page would drop under 560 dp).

### Changed

- Account, notifications and the sidebar toggle moved to the top of the desktop sidebar (the Novità row is replaced by the bell).

### Added

- Page and tab transitions, staggered row fade after loading, tooltip exit animation.

## [0.4.1] - 2026-12-01

### Fixed

- Windows: the window can be moved again and edge clicks work; no double border on any platform.
- Flaky tests.

### Changed

- Liquid Glass on the desktop redone (brighter backdrop, specular edge light, softer shadows).
- A redesigned player capsule that adapts to the window width and sits only in the page column.
- Centred, width-limited pages; artist banner; crisper title-bar logo.
- Sidebar compression and exit animations for menus, dialogs and toasts.
- Fullscreen Stage as two centred columns; lyric lines measured in the right font.

### Added

- Discord Rich Presence reworked (reconnects, state line in Settings, «Scarica Psytify» button).
- Real music videos only (official video search, no still-image "Topic" clips).
- Faster playback start and clip fetch.
- Covers cached on disk and requested at the right size.

### Note

- The server needs the 0022 migration and a current yt-dlp for the faster, real-video features; Discord needs an
  application ID with the `psytify` asset.

## [0.4.0] - 2026-12-01

### Added

- Interface styles in Settings: Material (default), Liquid Glass (glass panels, with real refraction on
  Android 12+) and AMOLED (true black).
- A colour choice: from the artwork (default), eight fixed colours and, on Android, the system's Material You.
- Settings organised in categories.
- A new sign-in with a confirmation screen.
- Android: fullscreen lyrics (cover on the left and lyrics on the right in landscape) and fullscreen music video.
- Desktop: fullscreen music video with auto-hiding controls.

### Fixed

- Audio quality: 44.1 kHz tracks are now converted to the output rate with a high-quality resampler (before,
  linear interpolation caused audible artefacts in the highs).
- The equaliser presets no longer clip.
- No more clicks on pause, resume, stop and skip.
- Every track gets 1.5 dB of headroom against intersample overs, which makes playback slightly quieter.

### Changed

- On the software renderer, Liquid Glass on the desktop costs more CPU than Material; Material stays the default.

## [0.3.0] - 2026-12-01

### Added

- A new interface on desktop and Android: Material 3, dark, with colours taken from the artwork, blurred
  artwork backgrounds, a new Now Playing screen and Poppins type. The desktop gets a capsule player; Android
  gets a floating bottom bar and a mini player.
- A new logo (the lava-lamp P) and new app icons: the Windows exe icon, the AppImage icon and an Android
  adaptive and themed icon.
- Playlist import by link on desktop and Android: Spotify (best effort, up to about 100 tracks), YouTube /
  YouTube Music, Deezer and SoundCloud.
- System tray on Linux and Windows, with close-to-tray.
- An entry animation and new motion.
- Windows: music video (Media Foundation), system media controls and reduced motion taken from the system.
- More forgiving search and more lyrics sources.

### Changed

- The Windows release is a single .exe without a console window; the Linux release is an AppImage.
- The project licence is now AGPL-3.0.
- Playback redraws only when the progress visibly changes.

Search, lyrics and playlist-import improvements need the updated backend.

## [0.2.0] - 2026-11-28

### Added

- Android: a new native app in Kotlin and Jetpack Compose over the same Rust core (`android-app/`,
  `mobile/`). It updates the previous app in place and keeps its data. It has Home, search, library, album
  and artist pages, the full player with queue, synced lyrics and the video clip, the lock-screen and
  notification controls, downloads and offline playback, sign-in, friends, profiles, Jam and settings,
  plus TalkBack support, large fonts and an in-app update.
- Desktop: the v2 redesign.
  - Interface zoom (automatic with the window, or Ctrl+= / Ctrl+- / Ctrl+0) and one type scale.
  - Pages that fill the window.
  - Hover and press animations, page entrances and sliding panels, all off with «Riduci il movimento».
  - A sidebar that shrinks to icons (Ctrl+B), resizes by dragging and shows your library.
  - A side panel that shows the cover and the lyrics together, with the video clip in the same place.
  - The Stage (F) replaces the focus view and the full-screen video.
  - Sharper large covers.
- The playback position is kept across restarts.

### Changed

- The previous Android app (Iced) is retired; the Kotlin app replaces it.
- Source comments and documentation are in English.
- The core uses zbus 6 for the media controls and the reduced-motion watcher.

### Security

- rustix 1.1.6 (RUSTSEC-2026-0486).

## [0.1.0] - 2026-11-27

### Fixed

- Phone: the avatar drawer opens from the left, floats a little away from the screen edges with rounded
  corners, and slides in with a short spring instead of snapping to the edge.
- Windows: the volume and progress sliders (and the equalizer bands) show the hand cursor instead of
  the four-arrow move cursor.
- Track lists: leaving a row no longer switches off the hover of the row you just entered, which could
  leave the like heart and the row actions on the wrong row.
- Jam: creating or joining a room with nothing playing no longer hangs on "Connecting"; the room is read
  whether or not a track is playing.
- Friends: requests you send now show up right away ("Request sent" next to the person, and in the
  "Pending" list above your friends), and requests and invites you receive arrive on their own every
  15 seconds instead of only when the page is opened.
- Phone: opening Search no longer pops up the keyboard, and the equalizer bands can be dragged with a finger.

### Added

- Updates: a banner under the top bar (top of the page on the phone) when a new version is out, with
  Download and a close button; Settings → About has "Check now" and says if you are up to date. The app
  checks at startup and every six hours, and on Android a periodic check that finds a new release also
  posts a system notification. Local builds only check when you ask.
- Full-screen player: a vertical volume bar on the right edge that widens, turns lime and shows the
  percentage while you drag it, then settles back to a thin line.
- Jam: pick friends from the Jam page and send them an invite; invites appear in their Jam page and as a
  notice, with one tap to join. Joining a jam signed in uses your profile name by default.
- Phone: a bottom-sheet menu for tracks, albums, artists, playlists and the player (cover and title on
  top, big rows, and full-screen lists for playlists, download quality and the sleep timer).
- Phone: an avatar at the top of Home opens a drawer from the right with profile, news, friends, Jam,
  settings and sign-out; quick chips next to it replace the old logo and title.
- Phone: a download button in the player, and a Spotify-style action row on playlists with
  "download all" (two tracks at a time, one summary notice at the end).
- Phone: a Profile tab in the tab bar, and a Jam button in the full-screen player.
- In-app updates: at startup Psytify checks the latest release and offers it in Settings → About; the
  package comes through the backend, and Android hands it to the system installer.
- Desktop client for Arch Linux and Windows, and an Android app with a phone layout.
- Lossless playback (FLAC, WAV) and lossy formats through Symphonia, with ranged streaming and seeking.
- Home feed, search, artist and album pages, queue, shuffle, repeat, sleep timer and autoplay.
- Time-synced lyrics in a side panel and an immersive view; optional music video.
- Local playlists, likes, follows and saved albums.
- Downloads at a chosen quality when the license allows them.
- Jam: shared listening for up to 8 people.
- MPRIS media controls on Linux and an optional Clerk sign-in.
- Arch Linux package builder (`scripts/arch-package.sh`) and Android APK builder.
- Backend address configurable at run time (`PSYTIFY_API_URL`) and at build time (`PSYTIFY_DEFAULT_API_URL`).
- Dedicated phone layout: four tabs, a phone Home and Library, a thumb-sized full-screen player.
- Backend address editable in Settings → About, with a reset to the build default.
- Clerk sign-in configurable at build time (`PSYTIFY_DEFAULT_CLERK_ISSUER`, `PSYTIFY_DEFAULT_CLERK_CLIENT_ID`)
  and working on Android, where the sign-in page opens in the system browser.
- In-app sign-in branded as Psytify: email or username and password, sign-up with an email code,
  and GitHub, Google or Discord through the browser. Talks to the Clerk Frontend API directly,
  so the build needs only `PSYTIFY_DEFAULT_CLERK_ISSUER`.
- Profiles and friends: search people by username, send and accept friend requests, and open a
  friend's profile with what they are playing now, recent listens, top artists of the last 30 days,
  public playlists and mutual friends. Sharing listening activity can be turned off.
- Public playlists: any local playlist can be published to your profile.
- Android: playback controls on the lock screen and in the notification (title, artist, cover,
  Play, Pause, Next, Previous and seeking), also from headphones.
- Phone player: lyrics and the queue take the space under the cover, the progress bar can be dragged
  with a finger, and the cover shrinks to a thumbnail when lyrics or the queue are open.
- Discord Rich Presence on desktop ("Listening to Psytify" with track, artist, cover and time),
  through Discord's local IPC; build-time Application ID in `PSYTIFY_DEFAULT_DISCORD_APP_ID`.

### Changed

- `PSYTIFY_DEFAULT_CLERK_CLIENT_ID` and `clerk_client_id` are no longer used by the client.

[Unreleased]: https://github.com/psymariux/Psytify/compare/v0.2.0...main
[0.2.0]: https://github.com/psymariux/Psytify/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/psymariux/Psytify/releases/tag/v0.1.0
