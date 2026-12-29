#!/usr/bin/env python3
"""Psytify icons: Phosphor drawings behind the names the apps already use. Writes both platforms from one table.

Phosphor (MIT, https://phosphoricons.com) is read from its npm package (`assets/<weight>/<name>[-<weight>].svg`: filled
paths on a 256 grid). Pass the unpacked `package/` directory:
`npm pack @phosphor-icons/core@2.1.1 && tar -xzf phosphor-icons-core-2.1.1.tgz` gives it.

Writes
  design/assets/icons/phosphor/<key>.svg                              the desktop icons, painted as an alpha mask
                                                                      (`desktop/src/md/icons.rs`), so black is enough;
  android-app/app/src/main/java/dev/psytify/app/ui/icon/<Name>.kt     the Android `SimpIcons.<Name>` icons;
  android-app/.../ui/icon/PsytifyMark.kt                              the mono brand mark as an ImageVector.
  android-app/.../ui/icon/PsytifyWord.kt                              the wordmark's letters and tittle as two ImageVectors.

Every public name stays; only the drawing changes. One family, three weights with one meaning each (D-049):
  regular   every control and every idle destination;
  fill      what is on (the open destination, a liked track) and the transport;
  duotone   the things with a character of their own: the DJ's moods, Wrapped's times of day. The second tone is the
            same colour at 20 %, so it works as a mask.

Usage: python3 design/tools/icons.py (path/to/phosphor/package | --mark-only)   (--mark-only also rewrites PsytifyWord.kt)      Python 3 standard library only. Idempotent.
"""
import json
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parents[1]
DESKTOP_DIR = REPO / "design" / "assets" / "icons" / "phosphor"
ANDROID_DIR = REPO / "android-app" / "app" / "src" / "main" / "java" / "dev" / "psytify" / "app" / "ui" / "icon"
MARK_SVG = REPO / "design" / "assets" / "brand" / "psytify-mark-mono.svg"
WORDMARK_SVG = REPO / "design" / "assets" / "brand" / "psytify-wordmark-on-dark.svg"
# The part of the wordmark lockup that holds the letters (x, y, width, height); the desktop crops the same box
# (`desktop/src/md/brand.rs`), so the opening animation's word is the same drawing on both.
WORD_VIEW = (236.0, 42.0, 485.0, 163.0)

# our key (the desktop file stem, snake_case; the Android name is the PascalCase of it) -> (phosphor name, weight)
R, F, D, B = "regular", "fill", "duotone", "bold"
MAP = {
    "play_arrow": ("play", F),
    "pause": ("pause", F),
    "skip_next": ("skip-forward", F),
    "skip_previous": ("skip-back", F),
    "skip_next_outline": ("skip-forward", R),
    "skip_previous_outline": ("skip-back", R),
    "play_circle": ("play-circle", R),
    "pause_circle": ("pause-circle", R),
    "shuffle": ("shuffle", R),
    "repeat": ("repeat", R),
    "repeat_one": ("repeat-once", R),
    "volume_up": ("speaker-high", R),
    "volume_down": ("speaker-low", R),
    "volume_off": ("speaker-x", R),
    "fast_forward": ("fast-forward", R),
    "fast_rewind": ("rewind", R),
    "forward5": ("arrow-clockwise", R),
    "replay5": ("arrow-counter-clockwise", R),
    "replay": ("arrow-counter-clockwise", R),
    "restart_alt": ("arrows-counter-clockwise", R),
    "speed": ("gauge", R),
    "favorite": ("heart", F),
    "favorite_border": ("heart", R),
    "star": ("star", F),
    "star_border": ("star", R),
    "thumb_up": ("thumbs-up", F),
    "thumb_up_outline": ("thumbs-up", R),
    "thumb_down": ("thumbs-down", F),
    "thumb_down_outline": ("thumbs-down", R),
    "thumbs_up_down": ("thumbs-up", R),
    "home": ("house", R),
    "home_fill": ("house", F),
    "search": ("magnifying-glass", R),
    "search_fill": ("magnifying-glass", F),
    "library_music": ("books", R),
    "library_music_fill": ("books", F),
    "settings": ("gear-six", R),
    "settings_fill": ("gear-six", F),
    "tune": ("sliders-horizontal", R),
    "sliders_horizontal": ("sliders-horizontal", R),
    "more_vert": ("dots-three-vertical", B),
    "arrow_back_ios_new": ("caret-left", R),
    "arrow_forward_ios": ("caret-right", R),
    "keyboard_arrow_down": ("caret-down", R),
    "keyboard_double_arrow_down": ("caret-double-down", R),
    "keyboard_double_arrow_left": ("caret-double-left", R),
    "keyboard_double_arrow_right": ("caret-double-right", R),
    "keyboard_double_arrow_up": ("caret-double-up", R),
    "arrow_outward": ("arrow-up-right", R),
    "left_panel_close": ("sidebar-simple", R),
    "left_panel_open": ("sidebar-simple", R),
    "fullscreen": ("corners-out", R),
    "fullscreen_exit": ("corners-in", R),
    "open_in_full": ("arrows-out-simple", R),
    "zoom_in": ("magnifying-glass-plus", R),
    "zoom_out": ("magnifying-glass-minus", R),
    "open_in_new": ("arrow-square-out", R),
    "picture_in_picture_alt": ("picture-in-picture", R),
    "unfold_less": ("arrows-in-line-vertical", R),
    "unfold_more": ("arrows-out-line-vertical", R),
    "drag_handle": ("dots-six", B),
    "sort": ("arrows-down-up", R),
    "grid_view": ("squares-four", R),
    "format_list_bulleted": ("list-bullets", R),
    "crop_square": ("square", R),
    "logout": ("sign-out", R),
    "add": ("plus", R),
    "add_circle_outline": ("plus-circle", R),
    "remove": ("minus", R),
    "close": ("x", R),
    "check": ("check", B),
    "done": ("check", B),
    "check_circle": ("check-circle", R),
    "delete": ("trash", R),
    "edit": ("pencil-simple", R),
    "content_copy": ("copy", R),
    "share": ("share-network", R),
    "share_2": ("share-network", R),
    "ios_share": ("export", R),
    "refresh": ("arrows-clockwise", R),
    "sync": ("arrows-clockwise", R),
    "sync_disabled": ("cloud-slash", R),
    "update": ("clock-clockwise", R),
    "send": ("paper-plane-tilt", R),
    "select_all": ("list-checks", R),
    "push_pin": ("push-pin", R),
    "playlist_add": ("list-plus", R),
    "person_add": ("user-plus", R),
    "user_plus": ("user-plus", R),
    "error": ("warning-circle", R),
    "info": ("info", R),
    "help": ("question", R),
    "notifications": ("bell", R),
    "notifications_fill": ("bell", F),
    "cloud_off": ("cloud-slash", R),
    "lock": ("lock-simple", R),
    "globe": ("globe-simple", R),
    "eye_off": ("eye-slash", R),
    "mail": ("envelope-simple", R),
    "shield_check": ("shield-check", R),
    "download": ("download-simple", R),
    "download_for_offline": ("arrow-circle-down", F),
    "download_for_offline_outlined": ("arrow-circle-down", R),
    "downloading": ("circle-notch", R),
    "album": ("vinyl-record", R),
    "music_note": ("music-notes", R),
    "queue_music": ("queue", R),
    "lyrics": ("microphone-stage", R),
    "lyrics_fill": ("microphone-stage", F),
    "graphic_eq": ("waveform", R),
    "headphones": ("headphones", R),
    "headphones_fill": ("headphones", F),
    "speaker": ("speaker-hifi", R),
    "movie": ("film-strip", R),
    "movie_off": ("video-camera-slash", R),
    "music_off": ("speaker-slash", R),
    "music_cast": ("screencast", R),
    "mic_off": ("microphone-slash", R),
    "subtitles": ("subtitles", R),
    "subtitles_off": ("subtitles-slash", R),
    "history": ("clock-counter-clockwise", R),
    "insights": ("sparkle", D),
    "sparkles": ("sparkle", R),
    "auto_graph": ("chart-line-up", R),
    "trending_up": ("trend-up", R),
    "sensors": ("broadcast", R),
    "sensors_fill": ("broadcast", F),
    "rss_feed": ("rss", R),
    "tips_and_updates": ("lightbulb", R),
    "receipt_long": ("receipt", R),
    "palette": ("palette", R),
    "keyboard": ("keyboard", R),
    "bolt": ("lightning", D),
    "explore": ("compass", D),
    "center_focus": ("target", D),
    "cassette": ("cassette-tape", D),
    "stop": ("stop", F),
    "person": ("user", R),
    "person_fill": ("user", F),
    "people_alt": ("users", R),
    "people_alt_fill": ("users", F),
    "groups": ("users-three", R),
    "smartphone": ("device-mobile", R),
    "laptop": ("laptop", R),
    "monitor_speaker": ("devices", R),
    "wifi": ("wifi-high", R),
    "access_alarm": ("alarm", R),
    "av_timer": ("timer", R),
    "calendar_today": ("calendar-blank", R),
    "clock": ("clock", D),
    "sunrise": ("sun-horizon", D),
    "sun": ("sun", D),
    "sunset": ("sun-dim", D),
    "moon": ("moon-stars", D),
    "trophy": ("trophy", D),
    "image_down": ("file-arrow-down", R),
    "comment_outline": ("chat-teardrop", R),
    "add_photo_alternate": ("image", R),
    "hide_image": ("image-broken", R),
}

# Drawings of our own on the same 256 grid, where Phosphor has none: the «explicit» mark, a filled square with its E.
OWN = {
    "explicit": [
        ("M56 32H200A24 24 0 0 1 224 56V200A24 24 0 0 1 200 224H56A24 24 0 0 1 32 200V56A24 24 0 0 1 56 32Z"
         "M96 80V176H164V158H116V136H156V118H116V98H164V80Z", 1.0),
    ],
}

# Present on one platform only (the rest are on both).
DESKTOP_ONLY = {
    "crop_square", "grid_view", "keyboard", "palette", "cassette", "home_fill", "search_fill", "library_music_fill",
    "settings_fill", "notifications_fill", "lyrics_fill", "sensors_fill", "people_alt_fill",
    "headphones_fill", "person_fill",
}
ANDROID_ONLY = {
    "access_alarm", "auto_graph", "calendar_today", "comment_outline", "done",
    "download_for_offline_outlined", "fast_forward", "fast_rewind", "forward5", "help", "ios_share",
    "keyboard_double_arrow_down", "keyboard_double_arrow_left", "keyboard_double_arrow_right",
    "keyboard_double_arrow_up", "mic_off", "movie_off", "music_cast", "music_off", "receipt_long", "replay",
    "replay5", "rss_feed", "select_all", "send", "speed", "subtitles",
    "subtitles_off", "sync", "sync_disabled", "thumb_down", "thumb_down_outline", "thumb_up", "thumb_up_outline",
    "thumbs_up_down", "tips_and_updates", "unfold_less", "unfold_more",
}
EXPECT_DESKTOP, EXPECT_ANDROID = 122, 145


def pascal(key):
    return "".join(part[:1].upper() + part[1:] for part in key.split("_"))


def num(x):
    s = f"{x:.4f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def attr_f(attrs, name, default=0.0):
    return float(attrs.get(name, default))


def node_to_d(tag, a):
    """SVG path data for one Lucide node (every shape becomes a path, absolute first move, so nodes never depend on
    each other's current point)."""
    if tag == "path":
        return a["d"]
    if tag == "circle":
        cx, cy, r = attr_f(a, "cx"), attr_f(a, "cy"), attr_f(a, "r")
        return (f"M{num(cx - r)} {num(cy)}a{num(r)} {num(r)} 0 1 0 {num(2 * r)} 0"
                f"a{num(r)} {num(r)} 0 1 0 {num(-2 * r)} 0Z")
    if tag == "ellipse":
        cx, cy, rx, ry = attr_f(a, "cx"), attr_f(a, "cy"), attr_f(a, "rx"), attr_f(a, "ry")
        return (f"M{num(cx - rx)} {num(cy)}a{num(rx)} {num(ry)} 0 1 0 {num(2 * rx)} 0"
                f"a{num(rx)} {num(ry)} 0 1 0 {num(-2 * rx)} 0Z")
    if tag == "rect":
        x, y, w, h = attr_f(a, "x"), attr_f(a, "y"), attr_f(a, "width"), attr_f(a, "height")
        rx = attr_f(a, "rx", a.get("ry", 0))
        ry = attr_f(a, "ry", rx)
        rx, ry = min(rx, w / 2), min(ry, h / 2)
        if rx == 0 and ry == 0:
            return f"M{num(x)} {num(y)}h{num(w)}v{num(h)}h{num(-w)}Z"
        return (f"M{num(x + rx)} {num(y)}H{num(x + w - rx)}A{num(rx)} {num(ry)} 0 0 1 {num(x + w)} {num(y + ry)}"
                f"V{num(y + h - ry)}A{num(rx)} {num(ry)} 0 0 1 {num(x + w - rx)} {num(y + h)}"
                f"H{num(x + rx)}A{num(rx)} {num(ry)} 0 0 1 {num(x)} {num(y + h - ry)}"
                f"V{num(y + ry)}A{num(rx)} {num(ry)} 0 0 1 {num(x + rx)} {num(y)}Z")
    if tag == "line":
        return f"M{a['x1']} {a['y1']}L{a['x2']} {a['y2']}"
    if tag in ("polyline", "polygon"):
        pts = re.findall(r"-?\d*\.?\d+", a["points"])
        pairs = [f"{pts[i]} {pts[i + 1]}" for i in range(0, len(pts) - 1, 2)]
        return "M" + "L".join(pairs) + ("Z" if tag == "polygon" else "")
    raise SystemExit(f"unsupported tag {tag}")


def drawing(package, key):
    """The paths of an icon, as (path data, opacity)."""
    if key in OWN:
        return OWN[key]
    name, weight = MAP[key]
    file = package / "assets" / weight / (f"{name}.svg" if weight == R else f"{name}-{weight}.svg")
    root = ET.parse(file).getroot()
    assert root.get("viewBox") == "0 0 256 256", file
    return [(el.get("d"), float(el.get("opacity", 1))) for el in root]


def desktop_svg(paths):
    body = "".join(
        f'<path d="{d}"/>' if alpha == 1 else f'<path d="{d}" opacity="{num(alpha)}"/>' for d, alpha in paths
    )
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="#000">{body}</svg>\n'


def header(version):
    return f"// Generated by design/tools/icons.py from Phosphor {version} (MIT, https://phosphoricons.com). Do not edit.\n"


def android_kt(name, paths, version):
    # The 256 grid scaled on the 24 one every call site and `debugRings` expect.
    scale = f"{24 / 256}f"
    body = "".join(
        "          addPath(\n"
        f'            pathData = PathParser().parsePathString("{d}").toNodes(),\n'
        "            fill = SolidColor(Color.Black),\n"
        + (f"            fillAlpha = {num(alpha)}f,\n" if alpha != 1 else "")
        + "          )\n"
        for d, alpha in paths
    )
    return (
        header(version)
        + "package dev.psytify.app.ui.icon\n\n"
        "import androidx.compose.ui.graphics.Color\n"
        "import androidx.compose.ui.graphics.SolidColor\n"
        "import androidx.compose.ui.graphics.vector.ImageVector\n"
        "import androidx.compose.ui.graphics.vector.PathParser\n"
        "import androidx.compose.ui.unit.dp\n\n"
        f"val SimpIcons.{name}: ImageVector\n"
        "  get() {\n"
        f"    if (_{name} != null) {{\n"
        f"      return _{name}!!\n"
        "    }\n"
        f"    _{name} =\n"
        "      ImageVector.Builder(\n"
        f'          name = "{name}",\n'
        "          defaultWidth = 24.dp,\n"
        "          defaultHeight = 24.dp,\n"
        "          viewportWidth = 24f,\n"
        "          viewportHeight = 24f,\n"
        "        )\n"
        "        .apply {\n"
        f"          addGroup(scaleX = {scale}, scaleY = {scale})\n" + body + "          clearGroup()\n"
        "        }\n"
        "        .buildSimpIcon()\n"
        f"    return _{name}!!\n"
        "  }\n\n"
        f"private var _{name}: ImageVector? = null\n"
    )


def mark_kt(version):
    """The mono brand mark (`psytify-mark-mono.svg`: fill-only paths, optionally inside one `<g transform>`)."""
    root = ET.parse(MARK_SVG).getroot()
    ns = "{http://www.w3.org/2000/svg}"
    group = root.find(f"{ns}g")
    tx = ty = 0.0
    scale = 1.0
    if group is not None and group.get("transform"):
        m = re.search(r"translate\(\s*(-?[\d.]+)[ ,]+(-?[\d.]+)\s*\)", group.get("transform"))
        if m:
            tx, ty = float(m.group(1)), float(m.group(2))
        m = re.search(r"scale\(\s*(-?[\d.]+)\s*\)", group.get("transform"))
        if m:
            scale = float(m.group(1))
    # Either one <g transform> of shapes, or the shapes straight under the root (the mark: one <path>, after a <title>).
    shapes = list(group) if group is not None else [el for el in root if el.tag != f"{ns}title"]
    view = [float(v) for v in root.get("viewBox").split()]
    assert view[:2] == [0, 0] and view[2] == view[3], "the mark is expected on a square 0 0 N N view box"
    size = num(view[2])
    paths = []
    for el in shapes:
        tag = el.tag.replace(ns, "")
        d = node_to_d(tag, dict(el.attrib))
        rule = "PathFillType.EvenOdd" if el.get("fill-rule") == "evenodd" else "PathFillType.NonZero"
        paths.append(
            "          addPath(\n"
            f'            pathData = PathParser().parsePathString("{d}").toNodes(),\n'
            f"            pathFillType = {rule},\n"
            "            fill = SolidColor(Color.Black),\n"
            "          )\n"
        )
    return (
        header(version)
        + "package dev.psytify.app.ui.icon\n\n"
        "import androidx.compose.ui.graphics.Color\n"
        "import androidx.compose.ui.graphics.PathFillType\n"
        "import androidx.compose.ui.graphics.SolidColor\n"
        "import androidx.compose.ui.graphics.vector.ImageVector\n"
        "import androidx.compose.ui.graphics.vector.PathParser\n"
        "import androidx.compose.ui.unit.dp\n\n"
        "/** The mono brand mark (psytify-mark-mono.svg): one colour, tinted by the caller. */\n"
        "val SimpIcons.PsytifyMark: ImageVector\n"
        "  get() {\n"
        "    if (_PsytifyMark != null) {\n"
        "      return _PsytifyMark!!\n"
        "    }\n"
        "    _PsytifyMark =\n"
        "      ImageVector.Builder(\n"
        '          name = "PsytifyMark",\n'
        f"          defaultWidth = {size}.dp,\n"
        f"          defaultHeight = {size}.dp,\n"
        f"          viewportWidth = {size}f,\n"
        f"          viewportHeight = {size}f,\n"
        "        )\n"
        "        .apply {\n"
        f"          addGroup(scaleX = {num(scale)}f, scaleY = {num(scale)}f, translationX = {num(tx)}f, "
        f"translationY = {num(ty)}f)\n" + "".join(paths) + "          clearGroup()\n"
        "        }\n"
        "        .build()\n"
        "    return _PsytifyMark!!\n"
        "  }\n\n"
        "private var _PsytifyMark: ImageVector? = null\n"
    )


def word_kt(version):
    """The wordmark's letters and its tittle (the lockup's second `<g transform>`: two fill-only paths), each as an
    ImageVector on the `WORD_VIEW` box, black, tinted by the caller (the letters in the text colour, the tittle in the
    accent)."""
    root = ET.parse(WORDMARK_SVG).getroot()
    ns = "{http://www.w3.org/2000/svg}"
    group = root.findall(f"{ns}g")[-1]
    m = re.search(r"translate\(\s*(-?[\d.]+)[ ,]+(-?[\d.]+)\s*\)\s*scale\(\s*(-?[\d.]+)\s*\)", group.get("transform"))
    tx, ty, scale = float(m.group(1)), float(m.group(2)), float(m.group(3))
    x0, y0, w, h = WORD_VIEW
    scale_f = f"{scale:.6f}".rstrip("0")  # the letters are 3300 units wide: keep the scale to six places
    paths = [el.get("d") for el in group if el.tag == f"{ns}path"]
    assert len(paths) == 2, "the wordmark's letters are one path and the tittle another"

    def vector(name, doc, d):
        return (
            f"/** {doc} */\n"
            f"val SimpIcons.{name}: ImageVector\n"
            "  get() {\n"
            f"    if (_{name} != null) {{\n"
            f"      return _{name}!!\n"
            "    }\n"
            f"    _{name} =\n"
            "      ImageVector.Builder(\n"
            f'          name = "{name}",\n'
            f"          defaultWidth = {num(w)}.dp,\n"
            f"          defaultHeight = {num(h)}.dp,\n"
            f"          viewportWidth = {num(w)}f,\n"
            f"          viewportHeight = {num(h)}f,\n"
            "        )\n"
            "        .apply {\n"
            f"          addGroup(scaleX = {scale_f}f, scaleY = {scale_f}f, translationX = {num(tx - x0)}f, "
            f"translationY = {num(ty - y0)}f)\n"
            "          addPath(\n"
            f'            pathData = PathParser().parsePathString("{d}").toNodes(),\n'
            "            pathFillType = PathFillType.NonZero,\n"
            "            fill = SolidColor(Color.Black),\n"
            "          )\n"
            "          clearGroup()\n"
            "        }\n"
            "        .build()\n"
            f"    return _{name}!!\n"
            "  }\n\n"
            f"private var _{name}: ImageVector? = null\n"
        )

    return (
        header(version)
        + "package dev.psytify.app.ui.icon\n\n"
        "import androidx.compose.ui.graphics.Color\n"
        "import androidx.compose.ui.graphics.PathFillType\n"
        "import androidx.compose.ui.graphics.SolidColor\n"
        "import androidx.compose.ui.graphics.vector.ImageVector\n"
        "import androidx.compose.ui.graphics.vector.PathParser\n"
        "import androidx.compose.ui.unit.dp\n\n"
        + vector("PsytifyWord", "The word \"Psytify\" of the wordmark (psytify-wordmark-on-dark.svg), one colour: the letters, tinted by the caller. "
                 f"{num(w)} x {num(h)} view box.", paths[0])
        + "\n"
        + vector("PsytifyWordTittle", "The record-style tittle of the wordmark's \"i\": the one place the warm accent appears, "
                 "tinted by the caller. Same view box as [PsytifyWord].", paths[1])
    )


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists() or path.read_text(encoding="utf-8") != text:
        path.write_text(text, encoding="utf-8")


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: icons.py (PHOSPHOR_PACKAGE_DIR | --mark-only); see the module docs")
    if sys.argv[1] == "--mark-only":
        # Rewrite only PsytifyMark.kt (no Phosphor package needed): keep the version of the generated header.
        target = ANDROID_DIR / "PsytifyMark.kt"
        m = re.search(r"from Phosphor ([\d.]+)", target.read_text(encoding="utf-8"))
        version = m.group(1) if m else "unknown"
        write(target, mark_kt(version))
        write(ANDROID_DIR / "PsytifyWord.kt", word_kt(version))
        print("PsytifyMark.kt, PsytifyWord.kt")
        return
    pkg = Path(sys.argv[1])
    version = json.loads((pkg / "package.json").read_text(encoding="utf-8"))["version"]

    names = set(MAP) | set(OWN)
    desktop = sorted(names - ANDROID_ONLY)
    android = sorted(names - DESKTOP_ONLY)
    assert len(desktop) == EXPECT_DESKTOP, f"{len(desktop)} desktop icons, expected {EXPECT_DESKTOP}"
    assert len(android) == EXPECT_ANDROID, f"{len(android)} Android icons, expected {EXPECT_ANDROID}"

    for key in desktop:
        write(DESKTOP_DIR / f"{key}.svg", desktop_svg(drawing(pkg, key)))
    for key in android:
        write(ANDROID_DIR / f"{pascal(key)}.kt", android_kt(pascal(key), drawing(pkg, key), version))
    write(ANDROID_DIR / "PsytifyMark.kt", mark_kt(version))
    write(ANDROID_DIR / "PsytifyWord.kt", word_kt(version))
    print(f"Phosphor {version}: {len(desktop)} desktop icons, {len(android)} Android icons, PsytifyMark")


if __name__ == "__main__":
    main()
