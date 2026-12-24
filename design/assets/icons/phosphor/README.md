# Phosphor icons

The one icon family of Psytify (Design Constitution, section 5; D-049). Source: [Phosphor](https://phosphoricons.com)
2.1.1, MIT licence (`LICENSE` in this folder).

These files are generated, do not edit them: `python3 design/tools/icons.py PACKAGE_DIR` reads the npm package
`@phosphor-icons/core` and the mapping table inside the script (our name to Phosphor name and weight), and writes

- this folder: one SVG per desktop icon (122), named like the constants of `desktop/src/md/icons.rs`;
- the Android `SimpIcons.*` ImageVectors (145) and `SimpIcons.PsytifyMark` in `android-app/.../ui/icon/`.

One weight, one meaning: regular for every control and idle destination, fill for what is on and for the transport,
duotone for the DJ's moods and Wrapped's times of day. `more_vert`, `drag_handle` and the check marks are bold: they are
made of dots or a single stroke and disappear at small sizes. `explicit.svg` is ours (Phosphor has none).

The desktop paints each file as an alpha mask in the colour of the moment (`paint_svg`), so the files are black, their
colour is ignored and the second tone of a duotone is an opacity.
