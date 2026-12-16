#!/usr/bin/env python3
"""Psytify icons: Lucide drawings behind the names the apps already use. Writes both platforms from one table.

Lucide (ISC, https://lucide.dev) is read from its npm package (`icons/*.svg` is not needed: `icon-nodes.json` holds every
icon as a list of [tag, attrs]). Point `LUCIDE_PKG` (or argv[1]) at the unpacked `package/` directory:
`npm pack lucide-static@1.89.0 && tar -xzf lucide-static-1.89.0.tgz` gives `package/`.

Writes
  design/assets/icons/lucide/<key>.svg                                the 111 desktop icons, painted as an alpha mask
                                                                      (`desktop/src/md/icons.rs`), so black is enough;
  android-app/app/src/main/java/dev/psytify/app/ui/icon/<Name>.kt     the 145 Android `SimpIcons.<Name>` icons;
  android-app/.../ui/icon/PsytifyMark.kt                              the mono brand mark as an ImageVector.
  android-app/.../ui/icon/PsytifyWord.kt                              the wordmark's letters and tittle as two ImageVectors.

Every public name stays; only the drawing changes. All icons use one stroke (1.75, round caps and joins, 24 grid).
Style "fill" is the filled state of the same shape (heart, star, transport controls, thumbs).

Usage: python3 design/tools/icons.py [path/to/lucide/package | --mark-only]   (--mark-only also rewrites PsytifyWord.kt)      Python 3 standard library only. Idempotent.
"""
import json
import os
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parents[1]
DESKTOP_DIR = REPO / "design" / "assets" / "icons" / "lucide"
ANDROID_DIR = REPO / "android-app" / "app" / "src" / "main" / "java" / "dev" / "psytify" / "app" / "ui" / "icon"
MARK_SVG = REPO / "design" / "assets" / "brand" / "psytify-mark-mono.svg"
WORDMARK_SVG = REPO / "design" / "assets" / "brand" / "psytify-wordmark-on-dark.svg"
# The part of the wordmark lockup that holds the letters (x, y, width, height); the desktop crops the same box
# (`desktop/src/md/brand.rs`), so the opening animation's word is the same drawing on both.
WORD_VIEW = (250.0, 56.0, 477.0, 138.0)

STROKE_WIDTH = "1.75"

# Names are the canonical ones of `icon-nodes.json` (the package's `icons/*.svg` also carries the old aliases, which
# have the same drawing: history = rotate-ccw-clock, music = eighth-notes, trash-2 = trash, circle-help =
# circle-question-mark, circle-alert = circle-exclamation-point, fold/unfold-vertical = arrows-to/from-axis-dashed-
# horizontal).
#
# our key (the desktop file stem, snake_case; the Android name is the PascalCase of it) -> (lucide name, style)
S, F = "stroke", "fill"
MAP = {
    # transport and playback
    "play_arrow": ("play", F),
    "pause": ("pause", F),
    "skip_next": ("skip-forward", F),
    "skip_previous": ("skip-back", F),
    # the outline drawings of the same shapes: the lighter previous and next of the transport (D-020)
    "skip_next_outline": ("skip-forward", S),
    "skip_previous_outline": ("skip-back", S),
    "play_circle": ("circle-play", S),
    "pause_circle": ("circle-pause", S),
    "shuffle": ("shuffle", S),
    "repeat": ("repeat", S),
    "repeat_one": ("repeat-1", S),
    "volume_up": ("volume-2", S),
    "volume_down": ("volume-1", S),
    "volume_off": ("volume-x", S),
    "fast_forward": ("fast-forward", S),
    "fast_rewind": ("rewind", S),
    # judgement call: Lucide has no "5 seconds" variants; the nearest are the redo/undo arrows (the seconds are
    # not drawn, the call sites label the buttons).
    "forward5": ("redo-2", S),
    "replay5": ("undo-2", S),
    "replay": ("rotate-ccw", S),
    "restart_alt": ("refresh-ccw", S),
    "speed": ("gauge", S),
    # favourites and ratings
    "favorite": ("heart", F),
    "favorite_border": ("heart", S),
    "star": ("star", F),
    "star_border": ("star", S),
    "thumb_up": ("thumbs-up", F),
    "thumb_up_outline": ("thumbs-up", S),
    "thumb_down": ("thumbs-down", F),
    "thumb_down_outline": ("thumbs-down", S),
    # Android-only, nearest: Lucide has no combined up/down thumbs.
    "thumbs_up_down": ("thumbs-up", S),
    # navigation and chrome
    "home": ("house", S),
    "search": ("search", S),
    "library_music": ("library", S),
    "settings": ("settings", S),
    "tune": ("sliders-horizontal", S),
    "sliders_horizontal": ("sliders-horizontal", S),
    "more_vert": ("ellipsis-vertical", S),
    "arrow_back_ios_new": ("chevron-left", S),
    "arrow_forward_ios": ("chevron-right", S),
    "keyboard_arrow_down": ("chevron-down", S),
    "keyboard_double_arrow_down": ("chevrons-down", S),
    "keyboard_double_arrow_left": ("chevrons-left", S),
    "keyboard_double_arrow_right": ("chevrons-right", S),
    "keyboard_double_arrow_up": ("chevrons-up", S),
    "arrow_outward": ("arrow-up-right", S),
    "left_panel_close": ("panel-left-close", S),
    "left_panel_open": ("panel-left-open", S),
    "fullscreen": ("maximize", S),
    "fullscreen_exit": ("minimize", S),
    "open_in_full": ("maximize-2", S),
    # the full-screen stage's lyric size (D-023)
    "zoom_in": ("zoom-in", S),
    "zoom_out": ("zoom-out", S),
    "open_in_new": ("external-link", S),
    "picture_in_picture_alt": ("picture-in-picture-2", S),
    "unfold_less": ("arrows-to-axis-dashed-horizontal", S),
    "unfold_more": ("arrows-from-axis-dashed-horizontal", S),
    "drag_handle": ("grip-horizontal", S),
    "sort": ("arrow-up-down", S),
    "grid_view": ("layout-grid", S),
    "format_list_bulleted": ("list", S),
    "crop_square": ("square", S),
    "logout": ("log-out", S),
    # actions
    "add": ("plus", S),
    "add_circle_outline": ("circle-plus", S),
    "remove": ("minus", S),
    "close": ("x", S),
    "check": ("check", S),
    "done": ("check", S),
    "check_circle": ("circle-check", S),
    "delete": ("trash", S),
    "edit": ("pencil", S),
    "content_copy": ("copy", S),
    "share": ("share-2", S),
    "share_2": ("share-2", S),
    "ios_share": ("share", S),
    "refresh": ("refresh-cw", S),
    "sync": ("refresh-cw", S),
    "sync_disabled": ("refresh-cw-off", S),
    "update": ("clock-arrow-up", S),
    "send": ("send", S),
    "select_all": ("list-checks", S),
    "push_pin": ("pin", S),
    "playlist_add": ("list-plus", S),
    "person_add": ("user-plus", S),
    "user_plus": ("user-plus", S),
    # status
    "error": ("circle-exclamation-point", S),
    "info": ("info", S),
    "help": ("circle-question-mark", S),
    "explicit": ("square-letter-e", S),
    "notifications": ("bell", S),
    "cloud_off": ("cloud-off", S),
    "lock": ("lock", S),
    "globe": ("globe", S),
    "eye_off": ("eye-off", S),
    "mail": ("mail", S),
    "shield_check": ("shield-check", S),
    "download": ("download", S),
    "download_for_offline": ("circle-arrow-down", S),
    "download_for_offline_outlined": ("circle-arrow-down", S),
    # judgement call: Material's "downloading" has no Lucide twin; a spinner arc says "in progress".
    "downloading": ("loader-circle", S),
    # media and library
    "album": ("disc-3", S),
    "music_note": ("eighth-notes", S),
    "queue_music": ("list-music", S),
    "lyrics": ("mic-vocal", S),
    "graphic_eq": ("audio-lines", S),
    "headphones": ("headphones", S),
    "speaker": ("speaker", S),
    "movie": ("film", S),
    "movie_off": ("video-off", S),  # nearest: Lucide has no film-off
    "music_off": ("volume-x", S),  # nearest: Lucide has no music-off
    "music_cast": ("cast", S),
    "mic_off": ("mic-off", S),
    "subtitles": ("captions", S),
    "subtitles_off": ("captions-off", S),
    "history": ("rotate-ccw-clock", S),
    "insights": ("sparkles", S),
    "sparkles": ("sparkles", S),
    "auto_graph": ("chart-spline", S),
    "trending_up": ("trending-up", S),
    "sensors": ("radio", S),
    "rss_feed": ("rss", S),
    "tips_and_updates": ("lightbulb", S),
    "receipt_long": ("receipt-text", S),
    "palette": ("palette", S),
    "keyboard": ("keyboard", S),
    # the DJ's vibes and transport (D-038, desktop and the phone's DJ stage): Energia, Scoperta, Focus, and stop
    "bolt": ("zap", S),
    "explore": ("compass", S),
    "center_focus": ("focus", S),
    "stop": ("square", F),
    # people, devices, time
    "person": ("user", S),
    "people_alt": ("users-round", S),
    "groups": ("users", S),
    "smartphone": ("smartphone", S),
    "laptop": ("laptop", S),
    "monitor_speaker": ("monitor-speaker", S),
    "wifi": ("wifi", S),
    "access_alarm": ("alarm-clock", S),
    "av_timer": ("timer", S),
    "calendar_today": ("calendar", S),
    # Wrapped (D-039): the year's story names its numbers and its times of day with these
    "clock": ("clock", S),
    "sunrise": ("sunrise", S),
    "sun": ("sun", S),
    "sunset": ("sunset", S),
    "moon": ("moon", S),
    "trophy": ("trophy", S),
    "image_down": ("image-down", S),
    "comment_outline": ("message-square", S),
    "add_photo_alternate": ("image-plus", S),
    # a playlist's own image: choose or change it, take it away (D-026)
    "hide_image": ("image-off", S),
}

# Present on one platform only (the rest are on both).
DESKTOP_ONLY = {"crop_square", "grid_view", "keyboard", "palette"}
ANDROID_ONLY = {
    "access_alarm", "auto_graph", "calendar_today", "comment_outline", "done",
    "download_for_offline_outlined", "fast_forward", "fast_rewind", "forward5", "help", "ios_share",
    "keyboard_double_arrow_down", "keyboard_double_arrow_left", "keyboard_double_arrow_right",
    "keyboard_double_arrow_up", "mic_off", "movie_off", "music_cast", "music_off", "receipt_long", "replay",
    "replay5", "rss_feed", "select_all", "send", "speed", "subtitles",
    "subtitles_off", "sync", "sync_disabled", "thumb_down", "thumb_down_outline", "thumb_up", "thumb_up_outline",
    "thumbs_up_down", "tips_and_updates", "unfold_less", "unfold_more",
}
EXPECT_DESKTOP, EXPECT_ANDROID = 111, 145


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


def desktop_svg(nodes, style):
    parts = []
    for tag, attrs in nodes:
        fill = ' fill="#000"' if style == F and tag != "line" else ""
        body = "".join(f' {k}="{v}"' for k, v in attrs.items())
        parts.append(f"<{tag}{body}{fill}/>")
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" '
        f'stroke-width="{STROKE_WIDTH}" stroke-linecap="round" stroke-linejoin="round">' + "".join(parts) + "</svg>\n"
    )


def header(version):
    return f"// Generated by design/tools/icons.py from Lucide {version} (ISC, https://lucide.dev). Do not edit.\n"


def android_kt(name, nodes, style, version):
    paths = []
    for tag, attrs in nodes:
        d = node_to_d(tag, attrs)
        fill = "SolidColor(Color.Black)" if style == F and tag != "line" else "null"
        paths.append(
            "          addPath(\n"
            f'            pathData = PathParser().parsePathString("{d}").toNodes(),\n'
            f"            fill = {fill},\n"
            "            stroke = SolidColor(Color.Black),\n"
            f"            strokeLineWidth = {STROKE_WIDTH}f,\n"
            "            strokeLineCap = StrokeCap.Round,\n"
            "            strokeLineJoin = StrokeJoin.Round,\n"
            "          )\n"
        )
    return (
        header(version)
        + "package dev.psytify.app.ui.icon\n\n"
        "import androidx.compose.ui.graphics.Color\n"
        "import androidx.compose.ui.graphics.SolidColor\n"
        "import androidx.compose.ui.graphics.StrokeCap\n"
        "import androidx.compose.ui.graphics.StrokeJoin\n"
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
        "        .apply {\n" + "".join(paths) + "        }\n"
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
    # Either one <g transform> of shapes, or the shapes straight under the root (R3 Kiku: one <path>, after a <title>).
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
    if sys.argv[1:] == ["--mark-only"]:
        # Rewrite only PsytifyMark.kt (no Lucide package needed): keep the Lucide version of the generated header.
        target = ANDROID_DIR / "PsytifyMark.kt"
        m = re.search(r"from Lucide ([\d.]+)", target.read_text(encoding="utf-8"))
        version = m.group(1) if m else "unknown"
        write(target, mark_kt(version))
        write(ANDROID_DIR / "PsytifyWord.kt", word_kt(version))
        print("PsytifyMark.kt, PsytifyWord.kt")
        return
    pkg_arg = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("LUCIDE_PKG", "")
    if not pkg_arg:
        raise SystemExit("usage: icons.py <lucide-static package dir> | --mark-only (or set LUCIDE_PKG); see the module docs")
    pkg = Path(pkg_arg)
    nodes = json.loads((pkg / "icon-nodes.json").read_text(encoding="utf-8"))
    version = json.loads((pkg / "package.json").read_text(encoding="utf-8"))["version"]

    missing = sorted({lucide for lucide, _ in MAP.values() if lucide not in nodes})
    if missing:
        raise SystemExit(f"Lucide {version} has no icon named: {', '.join(missing)}")

    desktop = sorted(set(MAP) - ANDROID_ONLY)
    android = sorted(set(MAP) - DESKTOP_ONLY)
    assert len(desktop) == EXPECT_DESKTOP, f"{len(desktop)} desktop icons, expected {EXPECT_DESKTOP}"
    assert len(android) == EXPECT_ANDROID, f"{len(android)} Android icons, expected {EXPECT_ANDROID}"

    for key in desktop:
        lucide, style = MAP[key]
        write(DESKTOP_DIR / f"{key}.svg", desktop_svg(nodes[lucide], style))
    for key in android:
        lucide, style = MAP[key]
        write(ANDROID_DIR / f"{pascal(key)}.kt", android_kt(pascal(key), nodes[lucide], style, version))
    write(ANDROID_DIR / "PsytifyMark.kt", mark_kt(version))
    write(ANDROID_DIR / "PsytifyWord.kt", word_kt(version))
    print(f"Lucide {version}: {len(desktop)} desktop icons, {len(android)} Android icons, PsytifyMark")


if __name__ == "__main__":
    main()
