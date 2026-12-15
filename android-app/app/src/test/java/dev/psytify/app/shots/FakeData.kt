package dev.psytify.app.shots

import dev.psytify.app.rust.AccountLine
import dev.psytify.app.rust.Art
import dev.psytify.app.rust.Band
import dev.psytify.app.rust.Chip
import dev.psytify.app.rust.Credit
import dev.psytify.app.rust.DownloadMark
import dev.psytify.app.rust.Header
import dev.psytify.app.rust.HeaderButton
import dev.psytify.app.rust.HomeSnapshot
import dev.psytify.app.rust.HomeStatus
import dev.psytify.app.rust.LyricLine
import dev.psytify.app.rust.LyricsSnapshot
import dev.psytify.app.rust.LyricsStatus
import dev.psytify.app.rust.MotionChoice
import dev.psytify.app.rust.PageAction
import dev.psytify.app.rust.PageStatus
import dev.psytify.app.rust.PageView
import dev.psytify.app.rust.PlaybackSnapshot
import dev.psytify.app.rust.PlayerState
import dev.psytify.app.rust.RepeatMode
import dev.psytify.app.rust.RowState
import dev.psytify.app.rust.Select
import dev.psytify.app.rust.SettingsSnapshot
import dev.psytify.app.rust.Shelf
import dev.psytify.app.rust.ShelfKind
import dev.psytify.app.rust.StyleChoice
import dev.psytify.app.rust.Tile
import dev.psytify.app.rust.TrackItem
import dev.psytify.app.rust.UpdateControl
import dev.psytify.app.rust.UpdateLine
import dev.psytify.app.rust.Row as PageRow

/** The made-up catalogue of the screenshots: the same names as the desktop's offline fixture. */
object FakeData {
    private fun track(id: String, title: String, artist: String, album: String, cover: String, seconds: Int) =
        TrackItem(id, title, artist, album, cover, (seconds * 1000).toULong())

    val mizu = track("t1", "Mizu", "Yuki Brandolini", "Mizu e Mattoni", FakeArt.MIZU, 201)

    val queue: List<TrackItem> = listOf(
        mizu,
        track("t2", "Riva nord", "Yuki Brandolini", "Mizu e Mattoni", FakeArt.SEIGAIHA, 188),
        track("t3", "Treno delle sei", "Sora Ferri", "Treno delle sei", FakeArt.TRAIN, 214),
        track("t4", "Canale uno", "Hana Colombo", "Canale uno", FakeArt.CANAL, 176),
    )

    val playback = PlaybackSnapshot(
        version = 1u,
        state = PlayerState.Playing,
        track = mizu,
        positionMs = 97_000u,
        running = false,
        queueLength = 9u,
        queuePosition = 0u,
        queueVersion = 1u,
        hasNext = true,
        shuffle = false,
        repeat = RepeatMode.OFF,
        volume = 1f,
        muted = false,
        deviceError = null,
        liked = true,
    )

    val home = HomeSnapshot(
        version = 1u,
        status = HomeStatus.Ready,
        shelves = listOf(
            Shelf(
                ShelfKind.LISTENED,
                "Ascoltati di recente",
                listOf(
                    Tile("l1", "Sera ai Navigli", "Playlist · 4 di 11", FakeArt.SEIGAIHA),
                    Tile("l2", "Treno delle sei", "Playlist · 2 di 9", FakeArt.TRAIN),
                    Tile("l3", "Canale uno", "Album · 12 min", FakeArt.CANAL),
                    Tile("l4", "Haru Senza Fretta", "Album · 3 di 8", FakeArt.SPRING),
                ),
            ),
            Shelf(
                ShelfKind.RELEASES,
                "Uscite recenti",
                // As the bridge builds it from the core's feed, the recent tracks merged with the backend's new
                // releases (`GET /v1/releases/new`, the desktop `catalog` fixture's list): a followed artist's new
                // single leads, then the other really new releases with their original date, then the rest.
                listOf(
                    Tile("n1", "Lucciole sul Po", "Singolo · Yuki Brandolini", FakeArt.CANAL, "Nuova uscita · 10.12.2026"),
                    Tile("r1", "Yoru no Naviglio", "Album · Marea Kuroi", FakeArt.SEIGAIHA, "Nuova uscita · 05.12.2026"),
                    Tile("n2", "Stelle di Kyoto", "Album · Notturno Haru", FakeArt.FOG, "Nuova uscita · 03.12.2026"),
                    Tile("r2", "Piccole Lanterne", "Album · Aoi Gatti", FakeArt.LANTERNS),
                    Tile("r4", "Mizu e Mattoni", "Album · Yuki Brandolini", FakeArt.MIZU),
                ),
            ),
            Shelf(
                ShelfKind.MIXES,
                "Creati per te",
                // As the bridge builds it from the core's personal mixes (D-037): the mix's name, the artists, the lead
                // cover and the mono kicker as the badge. The last one has no picture: the typographic card.
                listOf(
                    Tile("mix:daily-1", "Daily Mix 1", "Marea Kuroi, Notturno Haru e altri 3", FakeArt.FOG, "01 · DAILY MIX"),
                    Tile("mix:daily-2", "Daily Mix 2", "Aoi Gatti e Yuki Brandolini", FakeArt.SPRING, "02 · DAILY MIX"),
                    Tile("mix:discovery", "Mix Scoperta", "Lagune, Kaze e altri 5", FakeArt.LANTERNS, "04 · SCOPERTA"),
                    Tile("mix:night", "Mix Notturno", "Notturno Haru e Marea Kuroi", null, "05 · NOTTURNO"),
                ),
            ),
        ),
    )

    /** The Home whose hero is a new release with a long title (a regression shot: it wraps on one edge). */
    val homeLongTitle = home.copy(
        shelves = home.shelves.map { shelf ->
            if (shelf.kind != ShelfKind.RELEASES) {
                shelf
            } else {
                shelf.copy(
                    tiles = listOf(
                        Tile(
                            "r0",
                            "Yoru no Naviglio (Notte Lunga sul Canale)",
                            "Album · Marea Kuroi",
                            FakeArt.SEIGAIHA,
                            "Nuova uscita · 05.12.2026",
                        ),
                    ) + shelf.tiles,
                )
            }
        },
    )

    private fun albumTrack(n: Int, title: String, time: String, state: RowState = RowState.IDLE, download: DownloadMark = DownloadMark.NONE) =
        PageRow.Track("a$n", n.toUInt(), null, title, "Marea Kuroi", time, state, true, download)

    val album = PageView(
        version = 1u,
        title = "Yoru no Naviglio",
        header = Header(
            kicker = "Album · 2026",
            title = "Yoru no Naviglio",
            subtitle = "Marea Kuroi",
            subtitleOpens = true,
            meta = "4 brani · 14 min",
            art = Art.Cover(FakeArt.SEIGAIHA),
            buttons = listOf(
                HeaderButton(PageAction.PLAY, "Riproduci", true, false, true),
                HeaderButton(PageAction.SHUFFLE, "Casuale", false, false, true),
                HeaderButton(PageAction.SAVE, "Salva", false, true, true),
                HeaderButton(PageAction.DOWNLOAD_ALL, "Scarica", false, false, true),
            ),
            note = null,
            publicToggle = null,
            showOwnerStrip = false,
            ownerAvatar = null,
            canInvite = false,
        ),
        status = PageStatus.Ready,
        total = 6u,
        rows = listOf(
            albumTrack(1, "Luci sull'acqua", "2:48", RowState.PLAYING, DownloadMark.SAVED),
            albumTrack(2, "Tram di mezzanotte", "3:41"),
            albumTrack(3, "Ocha e caffè", "4:34"),
            albumTrack(4, "Ritorno a Porta Genova", "2:57", download = DownloadMark.SAVED),
            PageRow.Heading("credits", "Crediti", ""),
            PageRow.Note("note", "Luci sull'acqua: CC BY, Marea Kuroi", dev.psytify.app.rust.Tone.PLAIN),
        ),
    )

    val playlist = PageView(
        version = 1u,
        title = "Sera ai Navigli",
        header = Header(
            kicker = "Playlist privata",
            title = "Sera ai Navigli",
            subtitle = "Marea",
            subtitleOpens = false,
            meta = "4 brani, 14 min",
            art = Art.Cover(FakeArt.SEIGAIHA),
            buttons = listOf(
                HeaderButton(PageAction.PLAY, "Riproduci", true, false, true),
                HeaderButton(PageAction.SHUFFLE, "Casuale", false, false, true),
                HeaderButton(PageAction.SHARE, "Condividi", false, false, true),
                HeaderButton(PageAction.INVITE_COLLABORATORS, "Invita collaboratori", false, false, true),
                HeaderButton(PageAction.DOWNLOAD_ALL, "Scarica", false, false, true),
            ),
            note = "Luci basse, acqua ferma e un treno in lontananza.",
            publicToggle = false,
            showOwnerStrip = true,
            ownerAvatar = null,
            canInvite = true,
        ),
        status = PageStatus.Ready,
        total = 4u,
        rows = listOf(
            PageRow.Track("p1", 1u, Art.Cover(FakeArt.SEIGAIHA), "Luci sull'acqua", "Marea Kuroi", "2:48", RowState.PLAYING, true, DownloadMark.SAVED),
            PageRow.Track("p2", 2u, Art.Cover(FakeArt.MIZU), "Mizu", "Yuki Brandolini", "3:21", RowState.IDLE, true, DownloadMark.NONE),
            PageRow.Track("p3", 3u, Art.Cover(FakeArt.TRAIN), "Treno delle sei", "Sora Ferri", "3:34", RowState.IDLE, true, DownloadMark.NONE),
            PageRow.Track("p4", 4u, Art.Cover(FakeArt.CANAL), "Canale uno", "Hana Colombo", "2:56", RowState.IDLE, true, DownloadMark.NONE),
        ),
    )

    val artist = PageView(
        version = 1u,
        title = "Marea Kuroi",
        header = Header(
            kicker = "Artista",
            title = "Marea Kuroi",
            subtitle = null,
            subtitleOpens = false,
            meta = "12 400 ascoltatori al mese",
            art = Art.Round(FakeArt.PORTRAIT),
            buttons = listOf(
                HeaderButton(PageAction.PLAY, "Riproduci", true, false, true),
                HeaderButton(PageAction.SHUFFLE, "Casuale", false, false, true),
                HeaderButton(PageAction.RADIO, "Radio", false, false, true),
                HeaderButton(PageAction.FOLLOW, "Segui", false, false, true),
            ),
            note = null,
            publicToggle = null,
            showOwnerStrip = false,
            ownerAvatar = null,
            canInvite = false,
        ),
        status = PageStatus.Ready,
        total = 7u,
        rows = listOf(
            PageRow.Heading("h-top", "Brani popolari", ""),
            PageRow.Track("x1", 1u, Art.Cover(FakeArt.SEIGAIHA), "Luci sull'acqua", "Marea Kuroi", "2:48", RowState.IDLE, true, DownloadMark.SAVED),
            PageRow.Track("x2", 2u, Art.Cover(FakeArt.SEIGAIHA), "Tram di mezzanotte", "Marea Kuroi", "3:41", RowState.IDLE, true, DownloadMark.NONE),
            PageRow.Track("x3", 3u, Art.Cover(FakeArt.SEIGAIHA), "Ocha e caffè", "Marea Kuroi", "4:34", RowState.IDLE, true, DownloadMark.NONE),
            PageRow.Heading("h-albums", "Album", ""),
            PageRow.Item("x4", Art.Cover(FakeArt.SEIGAIHA), "Yoru no Naviglio", "Album · 2026", RowState.IDLE),
            PageRow.Item("x5", Art.Cover(FakeArt.FOG), "Nebbia sul Lago", "EP · 2025", RowState.IDLE),
        ),
    )

    val search = PageView(
        version = 1u,
        title = "Cerca",
        header = null,
        status = PageStatus.Ready,
        total = 9u,
        rows = listOf(
            PageRow.Chips("chips", listOf(Chip("Tutto", true), Chip("Brani", false), Chip("Album", false), Chip("Artisti", false), Chip("Playlist", false))),
            PageRow.Heading("h-tracks", "Brani", ""),
            PageRow.Track("s1", null, Art.Cover(FakeArt.SEIGAIHA), "Luci sull'acqua", "Marea Kuroi", "2:48", RowState.IDLE, true, DownloadMark.NONE),
            PageRow.Track("s2", null, Art.Cover(FakeArt.MIZU), "Mizu", "Yuki Brandolini", "3:21", RowState.PLAYING, true, DownloadMark.SAVED),
            PageRow.Track("s3", null, Art.Cover(FakeArt.TRAIN), "Treno delle sei", "Sora Ferri", "3:34", RowState.IDLE, true, DownloadMark.NONE),
            PageRow.Heading("h-albums", "Album", ""),
            PageRow.Item("s4", Art.Cover(FakeArt.SEIGAIHA), "Yoru no Naviglio", "Album · Marea Kuroi", RowState.IDLE),
            PageRow.Item("s5", Art.Cover(FakeArt.LANTERNS), "Piccole Lanterne", "Album · Aoi Gatti", RowState.IDLE),
            PageRow.Item("s6", Art.Round(FakeArt.PORTRAIT), "Marea Kuroi", "Artista", RowState.IDLE),
        ),
    )

    val library = PageView(
        version = 1u,
        title = "Libreria",
        header = null,
        status = PageStatus.Ready,
        total = 8u,
        rows = listOf(
            PageRow.Chips("chips", listOf(Chip("Playlist", false), Chip("Album", false), Chip("Artisti", false))),
            PageRow.Item("liked", Art.Liked, "Brani che ti piacciono", "Playlist · 128 brani", RowState.IDLE),
            PageRow.Item("downloads", Art.Downloads, "Scaricati", "42 brani sul dispositivo", RowState.IDLE),
            PageRow.Item("p1", Art.Cover(FakeArt.SEIGAIHA), "Sera ai Navigli", "Playlist · 11 brani", RowState.IDLE),
            PageRow.Item("p2", Art.Cover(FakeArt.TRAIN), "Treno delle sei", "Playlist · 9 brani", RowState.PLAYING),
            PageRow.Item("p3", Art.Cover(FakeArt.FOG), "Nebbia sul Lago", "EP · Rin Moretti", RowState.IDLE),
            PageRow.Item("p4", Art.Cover(FakeArt.LANTERNS), "Piccole Lanterne", "Album · Aoi Gatti", RowState.IDLE),
            PageRow.Item("p5", Art.Round(FakeArt.PORTRAIT), "Marea Kuroi", "Artista", RowState.IDLE),
        ),
    )

    val lyrics = LyricsSnapshot(
        version = 1u,
        status = LyricsStatus.Synced(
            listOf(
                LyricLine(0u, "Sotto il ponte l'acqua tace", false),
                LyricLine(8_000u, "la luna scende sui mattoni", false),
                LyricLine(16_000u, "e io ascolto il tuo respiro", false),
                LyricLine(24_000u, "come un treno che non parte", false),
                LyricLine(32_000u, "mizu, mizu, resta qui", false),
                LyricLine(40_000u, "finché la notte non finisce", false),
                LyricLine(48_000u, "le lanterne sull'argine", false),
                LyricLine(56_000u, "contano i passi a due a due", false),
                LyricLine(64_000u, "e il fiume impara il tuo nome", false),
                LyricLine(72_000u, "lo ripete piano fino al mattino", false),
                LyricLine(80_000u, "domani saremo un'eco sull'acqua", false),
            ),
        ),
    )

    val settings = SettingsSnapshot(
        quality = Select(listOf("Automatica", "Alta", "Lossless"), 2u),
        qualityDetail = "FLAC fino a 24 bit",
        autoplay = true,
        sleep = Select(listOf("Spento", "15 min", "30 min"), 0u),
        motion = MotionChoice.FULL,
        motionOptions = listOf("Come il sistema", "Ridotto", "Completo"),
        style = StyleChoice.MATERIAL,
        styleOptions = listOf("Moonlit", "AMOLED"),
        accent = "psytify",
        eqEnabled = false,
        eqPreset = Select(listOf("Piatto", "Bassi"), 0u),
        bands = listOf(Band("60", 0f, "0 dB"), Band("250", 0f, "0 dB")),
        maxGainDb = 12f,
        downloadQuality = Select(listOf("Alta", "Lossless"), 1u),
        downloadDetail = "FLAC",
        folder = "Musica/Psytify",
        space = "1,2 GB usati",
        account = AccountLine.SignedIn("marea@example.org"),
        shareActivity = true,
        version = "0.4.3",
        update = UpdateLine("Psytify è aggiornato", UpdateControl.Check(false), false),
        clip = true,
        videoInsteadOfLyrics = false,
        credits = listOf(Credit("Geist", "SIL OFL")),
    )
}
