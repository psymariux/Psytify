# Lucide icons

The one icon family of Psytify (Design Constitution, section 5). Source: [Lucide](https://lucide.dev) 1.89.0, ISC
licence (`LICENSE` in this folder).

These files are generated, do not edit them: `python3 design/tools/icons.py` reads Lucide's `icon-nodes.json` and the
mapping table inside the script (our name to Lucide name and style), and writes

- this folder: one SVG per desktop icon (111), named like the constants of `desktop/src/md/icons.rs`;
- the Android `SimpIcons.*` ImageVectors (145) and `SimpIcons.PsytifyMark` in `android-app/.../ui/icon/`.

Every icon: 24 x 24 view box, stroke 1.75, round caps and joins. The filled state (heart, star, play, pause, skip,
thumbs) is the same shape with a fill as well.

The desktop paints each file as an alpha mask in the colour of the moment (`paint_svg`), so the files are black and
their colour is ignored. Names are kept from the earlier Material set, so call sites did not change.
