# Psytify: covers light the black, songs carve their own line

## The idea

Spotify boxes its covers in colour and gives every song the same grey line. Psytify doesn't:

1. **The cover lights the black.** Large, whole, never written on, in the page's corner; its light spills beside it.
2. **Il solco (the groove).** The seek line is the song's real shape, carved as audio arrives: quiet intro, drop, ending. Heard songs keep it in album lists: the library wears in like a record.

Not "mid": every page opens on a big picture and no two songs look alike. Not "exaggerated": controls stay put; no giant shapes, no mascot on the player. **Only covers and kaki `#FF8552` have colour.**

## Build order: 8 hours

### 1. Cover head (1 h 30)
A second layout in `components/page_header.rs`, `.cover_head()`, same builder.

- **Used by** album, playlist, liked songs, mix, artist, `source_page.rs`, DJ, Home. **Profile** keeps `.hero()` and its round avatar, minus the wash.
- **Art:** top 0, right 0, clipped by `corner_mask`, side `clamp(.38 × page, 208, 400)`; the head is as high. Uncropped, nothing over it. Artist photos become square; mosaics stay 2×2; liked songs keep the kaki field.
- **Spill:** a strip left of the art, 25% of its side: the cover's nearest quarter mirrored and blurred on the CPU (`covers.rs`), at 35%, under a `SHEET` gradient 100% → 0% towards the art. Mosaics use their top-left cover; the kaki field has none.
- **Text:** left 32, ends 24 before the art, bottom-aligned 24 above the foot. Title Geist 600, −2%: the largest of 60/48/40/32 that fits two lines and the head; at 32, three lines, then ellipsis with tooltip. Kicker and data 13/18. All `#EAE9E6`: over a white cover's spill, 4.8:1.
- **Page under 760:** the button row moves under the art, 16 lower, full width.
- **Enter:** a black edge slides off the art, right to left, 600 ms.
- **Sharpness:** `COVER_SIDE_MAX` 512 → 1024 (`core/src/artwork.rs`), `TIER_1024` in `covers.rs`, for heads, panel, full screen.

### 2. Shell (30 min)
- **Only the page keeps its `#121214` sheet**; sidebar and side panel lie on black (`sheet_of`, `app/mod.rs`).
- **Sidebar:** selected `#252528`, hover `#19191B`; live bars at the right of the playing item.
- **Side panel:** art whole, edge to edge; title 28/600 below; Cover/Video stays. Lyrics lose the coloured card: 20/28 on black, current line `#EAE9E6`, others `#929296`.

### 3. Solco and player bar (2 h 45)
**Data** (`core/src/player/solco.rs`): 480 equal time bins of mono RMS, before EQ and volume. Two writers:

- **Background:** a low-priority thread decodes with `SymphoniaSource`: the playing track, then the next (`prefetch_next`), then downloaded files when idle. It reads through a new `StreamBuffer::passive_reader()`, which waits without timeout and never requests bytes or moves the download. Files not decodable in order wait for completion.
- **Playhead:** the playing decoder (`decoder.rs`) writes its own blocks into the same bins. After a far seek the background waits at the hole while the line **carves under the playhead**; the rest fills when the download returns to the hole. The background's value replaces a partly heard bin.

**Height** = `(rms / ref)^1.5`, clamped 0.1–1. While carving, `ref` is fixed at 0.35, so drawn bars never move: an intro at 0.05 is low from the start, a drop at 0.40 full. When all are in, `ref` becomes the song's 98th percentile: one 400 ms ease, then saved.

**Key:** track id + file length (`total()`): switching FLAC/YouTube recarves; lists draw the latest. Only complete grooves are saved, in `config::cache_dir()/solchi.bin`: 2048 tracks, least recent dropped.

**Drawing** (`ProgressBar::solco`):
- `n = min(width / 3, 480)` bars, pitch `width / n`, bar ⅔ of it, centred vertically. Height 3–28 in the bar, 2–20 in lists.
- Played: kaki. Rest: `#6A6A70` (new token `SOLCO_REST`). Not carved: a 2-high line. You watch the line become the song.
- The playhead's bar follows the live level; still when paused.
- Hover: 2-wide white line and time tooltip. Drag, arrows, focus as today.

**Bar:** `BAR_H` 88 → 96, seek row 24 → 32, identical on every screen. `CENTRE_SHARE`, `CENTRE_MAX`, `plan()` and every button stay.

### 4. Home (1 h)
`w`, `h` = page size.
- **Head:** cover head with side `min(clamp(h − 352, 240, 400), .42w)`: the new release's cover, whole. Greeting 18/600 at (32, 24), hidden if side < 300. Remove "133 uscite" and the search pill (*Cerca* is in the sidebar).
- ***Riprendi*:** 16 under the head, when there is history: one row, no heading, neutral tiles 72 high, cover 72 flush left; 48×20 solco at right if carved and the tile is ≥ 300. Three tiles, two under 880.
- ***Creati per te*:** heading 24 lower; 64 below *Riprendi*, the mixes. **Name above its cover**, 14/20, 600, one line, on the sheet; 8 below, the square cover, whole and clean. Columns `floor((inner + 16) / 176)`, gap 16. No coloured bands, gradient or corner logo.

### 5. Album, playlist, artist, mix lists (45 min)
- Rows 52; hover `#1C1C1F`, number → play.
- **Album rows** drop the repeated thumbnail and gain a 160×20 solco before the heart, 96 wide on pages under 760. Unheard songs show the thin line.
- **Other lists** keep today's rows and thumbnails.

### 6. Full screen (45 min)
`H` = stage height (760 at 1440×900), `s = min(H − 76, .45w)` (648).
- **Art:** whole, full colour, flush top left, side `s`, spill on its right. **The spill follows the live bass**, 20–35%, smoothed over 300 ms.
- **Toolbar** moves top right, off the art.
- **Foot row**, 44 high, bottom 16: title and artist left, lyrics/clip/size buttons right.
- **Seek line and transport stay in the player bar.**
- **Lyrics:** x = `1.25s + 32`, from 88 to `H − 76`; 40/48 when the column is ≥ 560, else 28/36.
- **Lyrics off:** art centred, spill both sides.
- **Clip:** full stage as now; `SCRIM_FOOT` .90, AA-tested with grey text too.

### 7. DJ (30 min)
Cover head with the playing cover, fixed height:
- **Top 24:** persimmon 72, nodding as now, off the cover; beside it "In onda · Set 1 · 2 di 5" 13 and "Brother Louie · Modern Talking" 14, ellipsis.
- **12 below, what the DJ says is the headline:** weight 600, the largest of 22/30, 18/26, 15/22 fitting above the 24 foot; else 15/22 with ellipsis; a click opens all of it under the head. Idle: "Cosa mettiamo?"
- **Under the head, 16 lower, at every width:** Stop, change set, mute. The rest as today.

### 8. Search and Library (15 min)
- **Search:** only the best result changes: 200-high `#1C1C1F` card, art 200 whole, flush **right**; title 32.
- **Library:** title and actions share a row; covers min 168, gap 16.

## Sketches

Home, 1440×900, panel closed:
```
 ⌂ Home     ╭─────────────────────────────────────────────╮
 ⌕ Cerca    │ Buonanotte                   ░▒▓████████████│
 ∩ DJ       │ Nuova uscita                 ░▒▓████████████│
   Jam      │ Gimme That Shit Hard         ░▒▓COVER 400███│
   Amici    │ David Guetta                 ░▒▓████████████│
            │ (▶ Riproduci)(›)             ░▒▓████████████│
 Libreria   │ [▣ Creep ▂▅▇▃][▣ Sera ai Navigli][▣ Mizu ▃▇]│
 ♥ Piaciuti │ Creati per te                               │
 ↓ Scaricati│ Daily 1 Daily 2 Daily 3 Scoperta Energia Mix│
            │ [cover]·[cover]·[cover]·[cover]·[cover]·[c] │
            ╰─────────────────────────────────────────────╯
 ▣ Creep ♡        ⤨ ◁ (❚❚) ▷ ↻           ♬≡⤢◁)──
           1:19 ▂▃▂▃▅▃▇▇▆▃▂▃▇▇▇▅▂ 3:58
```

Full screen:
```
 ████████████████████▓▒░                       (≡ ⚙ ×)
 ████████████████████▓▒░    Nessuno ha fretta di tornare
 █████COVER 648██████▓▒░    SALE SULLA PELLE, PETALI
 ████████████████████▓▒░    Il treno dell'ultima sera
 ████████████████████▓▒░
 Mizu · Yuki Brandolini                           ♪ ⊕
 ▣ Mizu ♡         ⤨ ◁ (❚❚) ▷ ↻           ♬≡⤢◁)──
           1:22 ▁▂▃▅▇▇▅▃▅▇█▇▅▂▃▇█▇▃▁ 3:21
```

## Stays / goes

**Stays:** navigation, transport, shortcuts, Geist, Phosphor, kaki, current motion; Jam, Friends, Settings, Wrapped.

**Goes:** page washes, coloured lyrics card, sidebar and panel sheets, mix bands, Home search pill, grey backdrop.

## Check before calling it done

- **Home 1440×900:** page 752, head 400, *Riprendi* to 488, mix covers 580–745: all whole. **960×600:** page 452, mix names 392–412, visible.
- **560-wide page:** art 213, text 291; "Yoru no Naviglio (Notte Lunga)" fits two lines at 32; every button visible.
- **DJ, panel open:** page 792, head 301; a 195-character speech takes five lines at 22/30.
- **New FLAC, seek 0:10 → 2:30:** carves under the playhead, hole fills later, no extra request.
- **Reduced motion:** no slide, ease, live bar or moving spill.

Record it as D-055; update Constitution §3 (no extracted colour, `SOLCO_REST`, one sheet) and §8 (spill).
