# Worlds: a look at today, and three directions

The desktop redesign the owner asked for on 2026-12-28. The three directions below are a separate trial program. The owner
left the choice to an evaluation, and **A, «Meridiana», is now the desktop app**: decision D-057 in
[`design-decisions.md`](../design-decisions.md), with the Constitution, the tokens and the code.

## What the app has not been tried on yet

Looked at: every page by day and by night at 1440x900 with test data; Home, search, artist, a chart, full screen, clip and
3D scene on the live server; Home, search, full screen, clip and the Spotify settings at 960x600; Home, search, library, DJ
and full screen at 1920x1080. Not looked at, or only in part:

- A real display: only headless Weston. The owner has it open on theirs.
- The 3D scene at 960x600.
- Screen scaling other than 100%.
- Frame times in a long library, and the memory left after closing the 3D scene.
- The sung line over a clip.
- The Spotify library with a real account.
- Windows: neither the scene nor the clip over the whole window.

What must survive the redesign, function by function: [`inventory.md`](inventory.md).

## What does not work today

From 74 photographs of 0.9.0, all looked at.

1. Every plane is almost the same black. Nothing is near, far, lit or resting: the window has no light.
2. Kaki is the only colour, and there is little of it. A red record and a blue one get the same page.
3. Album, artist, playlist, mix and liked songs are one template: title left, cover flush right, fading to black.
4. The right panel repeats the cover, title and lyrics the bar already gives, and takes a third of a 960 px window.
5. "Creati per te" is a row of equal squares, and nothing on the Home is big enough to ask for a click.
6. Full screen is the page again: a cover beside text on black. No object, no depth, no moment.
7. Small grey text on dark grey, and small controls in the bar, the piece people look at most.
8. Empty, offline, downloads, friends and settings pages are a few lines at the top of a black field.
9. Kaki has one pose on one brown banner: a sticker, not a character.
10. The one page with colour, size and rhythm is Wrapped, which nobody meets by chance.

Three gaps found in the code on the way: the queue cannot be reordered on the desktop although the core has the command,
Enter in the search field only searches, and the sidebar's edge cannot be dragged. The inventory lists the others.

## What GPUI can do

At the revision pinned in `desktop/Cargo.toml` (`d31d107`), tried in a running program:

| Wanted | GPUI | How the trial does it |
| :-- | :-- | :-- |
| Hard sun, sharp shadows | Lists of shadows with offset, blur and spread | The shape repeated along the light, no blur |
| Free shapes with holes | Paths, holes included | Paper sheets, skylines, cut windows |
| A label that turns | Images cannot rotate | Turned on the CPU, 30 times a second |
| Round clipping | Rectangles only | Each picture rounds its own corners |
| Letter spacing | No | Baked into the font files |
| Blurred content, blend modes | No | Not used |
| A live 3D scene | No custom shaders, no shared texture on Linux | Its own graphics device on its own thread, copied into an image at each frame |

**Live 3D works inside a GPUI window.** The scene is path traced, so light, shadow and bounce are computed and not
painted. What moves is redrawn at every frame; the rest is refreshed a strip at a time. Paused, it finishes the picture
and sleeps. Leaving it stops the thread and drops the device.

## The numbers

Radeon 780M, the card the app uses, in a headless Weston at 1440x900. CPU is a share of one core.

| | CPU | Graphics card, of its full speed | Memory (RSS / PSS) |
| :-- | --: | --: | --: |
| Today, Home, nothing playing | 0.7% | not measured | 122 / 61 MB |
| Today, Home, playing | 2.9% | not measured | 131 / 70 MB |
| Today, full screen, playing | 4.0% | not measured | 126 / 64 MB |
| Trial, Home, playing: A, B, C | 1.1, 1.1, 1.8% | 1 to 3% | 206, 198, 199 / 112, 104, 105 MB |
| Trial, normal full screen, playing: A, B, C | 9.1, 0.9, 13.2% | 2 to 3% | 189, 160, 193 / 96, 66, 99 MB |
| Trial, 3D scene, playing: A, B, C | 24, 26, 28% | 12, 13, 23% | 249, 212, 213 / 199, 162, 163 MB |
| Trial, 3D scene, paused for 24 s: B | 0.0% | 1%, as at rest | 207 / 157 MB |

- **Start-up today:** first picture after 488 to 645 ms (three runs, offline, empty profile).
- **Frames today,** liked songs, playing: 16 a second, 2.5 ms each on average, 179 ms the slowest.
- **3D scene:** 60 frames a second on a quiet machine, 54 to 58 with other work going on. The card spends 4.7, 5.9 and 9.3 ms
  on a frame at its lowest clock. The first picture comes after 0.2 to 0.5 s.
- **Not a fair race.** The trial has no audio, network or library, so its CPU is flattering. It keeps every cover at full size,
  so its memory is not.
- **To bring down in phase 2:** the turning record makes the normal view of A and C dearer than today's full screen. After
  leaving the scene 19 to 55 MB stay behind.

## The three directions

Each has a Home, an album page, a normal full-screen view, a 3D scene and Kaki's page, by day and by night.

### A. Meridiana (sundial)

*White lacquer and records on a coloured table, under one sun that crosses it while the song plays.*

- **Matter:** thick white slabs with a lip and one hard shadow each. Buttons go down when pressed.
- **Bar:** the seek line is a sundial. The song's loudness stands on the plate and its shadows lean away from the sun,
  which is the handle. The sleeve in the bar has its record half out.
- **Album:** sleeve and record on the table, title beside them, the list on one slab.
- **Scene:** a turntable, the cover against the wall, the title standing in the light. The needle is where the song is.
- **Risk:** a turntable is a known image. Light, colour and scale have to make it ours.

### B. Città (city)

*An album is a line, a song is a stop, and the loudness builds the city.*

- **Matter:** enamel signs and lines. The yellow plate always means play and never anything else.
- **Bar:** the seek line is a skyline, and a small train is where the music is.
- **Album:** a sign as wide as the page, the cover, and the songs as stops on a vertical line.
- **Scene:** the cover seen from above. Its blocks rise as high as the song was loud, from the centre outwards, and a pin
  marks now. By night the windows are lit.
- **Risk:** the idea needs a finer loudness measure than today's (1296 moments a song instead of 480).

### C. Carta (paper)

*Every song is cut out of paper: the bar, the pages and the scene have the outline of its loudness.*

- **Matter:** cut sheets one over the other, windows of different shapes, punched tickets.
- **Bar:** its upper edge, as wide as the window, is the song. A small record rolls on it.
- **Album:** the list is a sheet whose edge is the whole album, with the playing song inked.
- **Scene:** sheets cut by the loudness, open around the cover. By night the light comes from below, as in a lantern.
- **Risk:** the busiest of the three over a long day.

The scenes do not depend on the pages: one direction's pages can hold another's scene.

## Shared by all three

- **Two full-screen views.** Normal is the default. The 3D scene is one click away in the same place, and the choice is
  to be remembered. Same controls in the same places in both. 3D stays out of every other screen.
- **Eight hand-tuned worlds**, by day and by night. A cover picks one of them and never lends its raw colour. The rule
  (`world_of` in the trial) takes the world nearest to the cover's strongest hue, unless the edge of the cover would
  vanish in it. A cover without colour gets a world of its own, always the same.
- **Contrast**, computed for each direction's palettes: small text 4.7:1 or more, large titles 3.0:1 or more.
- **Difficult covers** (white, grey, missing) were photographed in every direction, in both full-screen views.
- **Real catalogue:** thirteen known records and one new release, with their real covers and track names, read from the
  public catalogue without signing in. Playlist names and loudness stay invented.

## Steps for the usual actions

| Action | Today | Target in the new design |
| :-- | :-- | :-- |
| Search a song and play it | 3 | 3 or fewer (Enter plays the best match) |
| Add the playing song to a playlist | 3 | 3 or fewer |
| Move a song in the queue | Not possible | 1 (drag) |
| Download an album from its page | 2 | 2 |
| Start the DJ | 1 on the Home card, 2 from the sidebar | No more than today |

The trial does not have menus, search or dragging, so the last column is a commitment and not a measurement.

## Not tried

- 960x600: elements collide, the trial is not laid out for it. 1920x1080 was looked at for the three Homes only.
- Keyboard focus, menus, reduced motion, screen scaling other than 100%.
- The trial on a real display: only headless Weston.
- The cover in the bar becoming the record: designed for, not animated yet.
- Real loudness. The profiles in the pictures are made up.
- The 3D titles are prepared by a script. In the app they have to be made from the font while it runs.
- Windows. The scene was only run on Linux, on the Radeon 780M and an RTX 5060.

## Running the trial

`~/.cache/psytify-worlds/try.sh [a|b|c]`. Keys: `1` `2` `3` direction, `H` Home, `A` album, `P` full screen, `S` scene, `D`
Kaki, `N` day or night, space, arrows, Esc.
