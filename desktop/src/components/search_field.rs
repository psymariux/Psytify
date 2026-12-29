// Campo di testo portato da Zed: `crates/gpui/examples/input.rs` al rev
// d31d1074a07b7bbaa43a52fef7847a00dd491baf del repository zed-industries/zed.
// Copyright (c) Zed Industries, Inc. License Apache-2.0 (https://www.apache.org/licenses/LICENSE-2.0).
// Psytify changes: single line with pixel look (tokens), a 1 AP caret that blinks only
// with the field focused, selection with `LINE_STRONG`, Ctrl keys (not Cmd), Esc action, history recall
// `on_change`/`on_submit`, search icon, `Ctrl K` hint, clear button, state
// disabled and loading; masked variant (password, code), tall and with the filter for
// characters.

//! SearchField: a text field with the corners of a key; focused, it has a ring in the action colour. On a slab it is a
//! tint; in the title bar ([`SearchField::on_table`]) it is lacquer lying on the table. Esc clears and then blurs;
//! Enter calls `on_submit`. The `plain` variant is the dialogs' field (without icons), where Esc closes the dialog.
//!
//! The `masked` variant is the field of a password or a code: it shows one dot per character, does not
//! copy or cut to the clipboard, does not give the real text to the input system (context requests
//! get the dots) and its `Debug` does not print it. The text is taken with [`SearchField::take`], which
//! empties the field at the same moment: whoever sends it to the core wraps it in `Secret` at once. `large` is the
//! 40 dp field of the forms (`CONTROL_H_LARGE`); `sanitize` and `max_chars` filter what is typed or
//! pasted (the username: lower case, digits and `_`).

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, InteractiveElement, IntoElement, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, ParentElement, Pixels,
    Point, Render, ShapedLine, SharedString, StatefulInteractiveElement, Style, Styled, TextRun,
    UTF16Selection, Window, actions, div, fill, point, px, relative, size,
};
use psytify_design::identity::lacquer::{KEY, LIP, THROW_KEY};
use psytify_design::sprite;
use psytify_design::tokens::motion::{CARET_BLINK_OFF_MS, CARET_BLINK_ON_MS};
use psytify_design::tokens::size::SEARCH_FIELD_MAX_W;
use unicode_segmentation::UnicodeSegmentation;

use super::icon_button::IconButton;
use crate::md::anim::MotionClock;
use crate::md::anim::request_refresh;
use crate::md::lacquer::standing;
use crate::theme::md::{self, MdText};
use crate::theme::{Ap, dp};

actions!(
    psytify_text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Escape,
        Submit
    ]
);

const CONTEXT: &str = "PsytifyTextInput";

/// Shortcuts of the field; to register once at start-up.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("delete", Delete, Some(CONTEXT)),
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new("shift-left", SelectLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", SelectRight, Some(CONTEXT)),
        KeyBinding::new("ctrl-a", SelectAll, Some(CONTEXT)),
        KeyBinding::new("ctrl-v", Paste, Some(CONTEXT)),
        KeyBinding::new("ctrl-c", Copy, Some(CONTEXT)),
        KeyBinding::new("ctrl-x", Cut, Some(CONTEXT)),
        KeyBinding::new("home", Home, Some(CONTEXT)),
        KeyBinding::new("end", End, Some(CONTEXT)),
        KeyBinding::new("escape", Escape, Some(CONTEXT)),
        KeyBinding::new("enter", Submit, Some(CONTEXT)),
    ]);
}

type OnText = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type OnKey = Rc<dyn Fn(&mut Window, &mut App)>;

/// The character a masked field shows in place of each of its own.
const MASK: char = '•';

/// The text to draw: the real one, or a dot per character.
fn shown_text(content: &str, masked: bool) -> SharedString {
    if masked { MASK.to_string().repeat(content.chars().count()).into() } else { content.to_owned().into() }
}

/// From a position in the real text (bytes) to the same position in the drawn text.
fn to_display(content: &str, offset: usize, masked: bool) -> usize {
    if !masked {
        return offset;
    }
    content.get(..offset).map_or(0, |head| head.chars().count()) * MASK.len_utf8()
}

/// From a position in the drawn text (bytes) to that in the real text, always on a character boundary.
fn from_display(content: &str, offset: usize, masked: bool) -> usize {
    if !masked {
        return offset;
    }
    let chars = offset / MASK.len_utf8();
    content.char_indices().nth(chars).map_or(content.len(), |(at, _)| at)
}

/// The text to insert after the field's filter and the character limit (counting the ones that remain).
fn admitted(
    new_text: &str,
    sanitize: Option<fn(&str) -> String>,
    max_chars: Option<usize>,
    kept: usize,
) -> String {
    let text = match sanitize {
        Some(filter) => filter(new_text),
        None => new_text.to_owned(),
    };
    match max_chars {
        Some(max) => text.chars().take(max.saturating_sub(kept)).collect(),
        None => text,
    }
}

/// What the `Debug` of a field says about its text: a masked field says only how many characters it has.
fn describe(content: &str, masked: bool) -> String {
    if masked { format!("[{} caratteri nascosti]", content.chars().count()) } else { format!("{content:?}") }
}

pub struct SearchField {
    id: ElementId,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    hovered: bool,
    disabled: bool,
    loading: bool,
    show_hint: bool,
    on_change: Option<OnText>,
    on_submit: Option<OnText>,
    /// A dialog's field: no search icon nor `Ctrl K` hint, and Esc calls `on_escape`.
    plain: bool,
    on_escape: Option<OnKey>,
    /// Password or code: dots in place of the characters, no clipboard, `Debug` without the text.
    masked: bool,
    /// Alto `CONTROL_H_LARGE` (i moduli di accesso e del profilo).
    large: bool,
    sanitize: Option<fn(&str) -> String>,
    max_chars: Option<usize>,
    /// A form field's icon at the start.
    leading_glyph: Option<crate::md::icons::Glyph>,
    /// Lacquer on the table instead of a tint on a slab.
    table: bool,
    /// A press on the field with the mouse (the title bar's opens the search page).
    on_press: Option<OnKey>,
}

impl std::fmt::Debug for SearchField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchField")
            .field("id", &self.id)
            .field("text", &describe(&self.content, self.masked))
            .field("masked", &self.masked)
            .finish_non_exhaustive()
    }
}

impl SearchField {
    pub fn new(
        id: impl Into<ElementId>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            // GPUI's Tab reads the sign on the handle, not the element's (`track_focus` with a given handle
            // ignores the element's `.tab_stop`): without it, Tab never reaches the field.
            focus_handle: cx.focus_handle().tab_stop(true),
            content: SharedString::default(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            hovered: false,
            disabled: false,
            loading: false,
            show_hint: true,
            on_change: None,
            on_submit: None,
            plain: false,
            on_escape: None,
            masked: false,
            large: false,
            sanitize: None,
            max_chars: None,
            leading_glyph: None,
            table: false,
            on_press: None,
        }
    }

    /// The title bar's field: it lies on the table.
    pub fn on_table(mut self) -> Self {
        self.table = true;
        self
    }

    /// Called when the field is pressed with the mouse; not when the keyboard reaches it.
    pub fn on_press(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }

    /// A icon at the start of a `plain` or `masked` field (the sign-in form's mail, lock…).
    pub fn leading(mut self, glyph: crate::md::icons::Glyph) -> Self {
        self.leading_glyph = Some(glyph);
        self
    }

    /// Without the `Ctrl K` hint, which belongs only to the title bar's search.
    pub fn without_hint(mut self) -> Self {
        self.show_hint = false;
        self
    }

    /// The field of a password or a code (no icons, as `plain`): see the module's header.
    pub fn masked(mut self) -> Self {
        self.masked = true;
        self.plain = true;
        self.show_hint = false;
        self
    }

    /// Height `CONTROL_H_LARGE` (40 dp), as the forms' fields.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// A filter for what is typed or pasted (removes or changes characters).
    pub fn sanitize(mut self, filter: fn(&str) -> String) -> Self {
        self.sanitize = Some(filter);
        self
    }

    /// At most `max` characters.
    pub fn max_chars(mut self, max: usize) -> Self {
        self.max_chars = Some(max);
        self
    }

    /// Takes the text and empties the field at the same moment, without calling `on_change` (whoever takes it knows
    /// that it is now empty). For the password and the code: whoever receives it wraps it in `Secret` at once.
    pub fn take(&mut self, cx: &mut Context<Self>) -> String {
        let text = self.content.to_string();
        self.content = SharedString::default();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.last_layout = None;
        cx.notify();
        text
    }

    /// Empties the field without calling `on_change` (a form that changes tab).
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        let _ = self.take(cx);
    }

    /// How many characters the field has.
    pub fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    /// A dialog's text field (the name of a playlist): no search icon, no
    /// hint and no clear key; Esc calls `on_escape` (closes the dialog).
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self.show_hint = false;
        self
    }

    pub fn on_escape(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_escape = Some(Rc::new(f));
        self
    }

    /// The whole text selected: typing replaces it (the proposed name of a playlist).
    pub fn select_all_text(mut self) -> Self {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.focus_handle = self.focus_handle.clone().tab_stop(!disabled);
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn with_text(mut self, text: impl Into<SharedString>) -> Self {
        self.content = text.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self
    }

    /// Turns the waiting indicator on or off (the search is in progress), even when the field already exists.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        if self.loading != loading {
            self.loading = loading;
            cx.notify();
        }
    }

    /// Replaces the text of an existing field (caret at the end), without calling `on_change`: whoever
    /// changes it sends the search itself.
    pub fn set_text(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = text.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.marked_range = None;
        cx.notify();
    }

    pub fn on_change(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// The field's text; a masked field never gives it (empty): it is taken only with [`Self::take`].
    pub fn text(&self) -> &str {
        if self.masked { "" } else { &self.content }
    }

    /// `on_change` receives the text; from a masked field it always receives an empty string (whoever listens knows
    /// only that it changed: [`Self::char_count`] says how long it is).
    fn changed(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.on_change.clone() {
            f(self.text(), window, cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    /// Esc: first clears the text, then (field already empty) removes the focus.
    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.on_escape.clone() {
            f(window, cx);
        } else if self.content.is_empty() {
            window.blur(cx);
        } else {
            self.clear(window, cx);
        }
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.on_submit.clone() {
            f(self.text(), window, cx);
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.content = SharedString::default();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        self.changed(window, cx);
        cx.notify();
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        window.focus(&self.focus_handle, cx);
        if let Some(f) = self.on_press.clone() {
            f(window, cx);
        }
        self.is_selecting = true;
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace('\n', " "), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        // A password does not go to the clipboard.
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed { self.selected_range.start } else { self.selected_range.end }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref()) else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        from_display(&self.content, line.closest_index_for_x(position.x - bounds.left()), self.masked)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for SearchField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        let text = self.content.get(range)?;
        // To the input system a masked field gives dots, never the real text.
        Some(if self.masked { shown_text(text, true).to_string() } else { text.to_owned() })
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let kept = self.content.chars().count() - self.content[range.clone()].chars().count();
        let new_text = &admitted(new_text, self.sanitize, self.max_chars, kept);
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        self.changed(window, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let kept = self.content.chars().count() - self.content[range.clone()].chars().count();
        let new_text = &admitted(new_text, self.sanitize, self.max_chars, kept);
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        self.changed(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != shown_text(&self.content, self.masked) {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let x = |offset| last_layout.x_for_index(to_display(&self.content, offset, self.masked));
        Some(Bounds::from_corners(
            point(bounds.left() + x(range.start), bounds.top()),
            point(bounds.left() + x(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx).into_iter().collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != shown_text(&self.content, self.masked) {
            return None;
        }
        let utf8_index =
            from_display(&self.content, last_layout.closest_index_for_x(line_point.x), self.masked);
        Some(self.offset_to_utf16(utf8_index))
    }
}

/// Element that draws text, selection and caret.
struct TextElement {
    input: Entity<SearchField>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl gpui::Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let masked = input.masked;
        // Positions are drawn over the shown text: for a masked field, the dots.
        let selected_range = to_display(&content, input.selected_range.start, masked)
            ..to_display(&content, input.selected_range.end, masked);
        let cursor = to_display(&content, input.cursor_offset(), masked);
        let style = window.text_style();
        let (display_text, text_color) = if content.is_empty() {
            let scheme = md::scheme();
            (
                input.placeholder.clone(),
                if input.disabled {
                    md::alpha(scheme.on_surface, 0.38)
                } else {
                    md::c(scheme.on_surface_variant)
                },
            )
        } else {
            let scheme = md::scheme();
            (
                shown_text(&content, masked),
                if input.disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface) },
            )
        };
        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let marked = input
            .marked_range
            .as_ref()
            .map(|range| to_display(&content, range.start, masked)..to_display(&content, range.end, masked));
        let runs = if let Some(marked_range) = marked.as_ref() {
            vec![
                TextRun { len: marked_range.start, ..run.clone() },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(gpui::UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun { len: display_text.len() - marked_range.end, ..run },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        // A placeholder wider than the field ends in an ellipsis instead of a clipped glyph.
        let (display_text, runs) = if content.is_empty() {
            let mut wrapper = window.text_system().line_wrapper(style.font(), font_size);
            let (text, runs) =
                wrapper.truncate_line(display_text, bounds.size.width, "…", &runs, gpui::TruncateFrom::End);
            (text, runs.into_owned())
        } else {
            (display_text, runs)
        };
        let line = window.text_system().shape_line(display_text, font_size, &runs, None);
        let cursor_pos = line.x_for_index(cursor);
        let ap = Ap::of(window);
        let (selection, cursor) = if selected_range.is_empty() {
            let caret_h = dp(16.0);
            let top = bounds.top() + (bounds.size.height - caret_h) / 2.0;
            (
                None,
                Some(fill(
                    Bounds::new(point(bounds.left() + cursor_pos, top), size(ap.one(), caret_h)),
                    md::primary(),
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(bounds.left() + line.x_for_index(selected_range.start), bounds.top()),
                        point(bounds.left() + line.x_for_index(selected_range.end), bounds.bottom()),
                    ),
                    md::alpha(md::scheme().primary, 0.35),
                )),
                None,
            )
        };
        PrepaintState { line: Some(line), cursor, selection }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(&focus_handle, ElementInputHandler::new(bounds, self.input.clone()), cx);
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection)
        }
        if let Some(line) = prepaint.line.take() {
            // A text drawing error has no remedy here: the field's frame is skipped.
            let _ = line.paint(bounds.origin, window.line_height(), gpui::TextAlign::Left, None, window, cx);
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                // Stepped caret: 530 ms on, 530 ms off. The redraw is scheduled only when focused. With
                // reduced motion the caret stays on and there is no timer.
                let period = u64::from(CARET_BLINK_ON_MS + CARET_BLINK_OFF_MS);
                let store = cx.global::<MotionClock>();
                let (now, steady) = (store.elapsed_ms(), store.reduce_motion());
                let phase = now % period;
                if steady {
                    window.paint_quad(cursor);
                } else if phase < u64::from(CARET_BLINK_ON_MS) {
                    window.paint_quad(cursor);
                    request_refresh(window, cx, u64::from(CARET_BLINK_ON_MS) - phase);
                } else {
                    request_refresh(window, cx, period - phase);
                }
            }
            self.input.update(cx, |input, _cx| {
                input.last_layout = Some(line);
                input.last_bounds = Some(bounds);
            });
        }
    }
}

impl Render for SearchField {
    /// The magnifier (or the form's own glyph) at the start, the clear button at the end. `large` (forms) is 52 dp, the
    /// others 44, the one on the table 40.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = md::scheme();
        let focused = self.focus_handle.is_focused(window) && !self.disabled;
        let icon_tint =
            if self.disabled { md::alpha(scheme.on_surface, 0.38) } else { md::c(scheme.on_surface_variant) };
        let leading = if let Some(glyph) = self.leading_glyph.filter(|_| self.plain) {
            let tint = if focused { md::c(scheme.primary) } else { icon_tint };
            Some(crate::md::icons::Icon::new(glyph, tint).size(22.0).into_any_element())
        } else if self.plain {
            None
        } else if self.loading {
            Some(crate::md::progress::Spinner::new().into_any_element())
        } else {
            Some(crate::md::icons::Icon::new(crate::md::icons::SEARCH, icon_tint).into_any_element())
        };
        let trailing = if self.plain {
            None
        } else if !self.content.is_empty() && !self.disabled {
            Some(
                IconButton::new(SharedString::from(format!("{:?}-clear", self.id)), sprite::ICON_CLOSE)
                    .size(30.0)
                    .glyph_size(17.0)
                    .tooltip("Cancella", Some("Esc"))
                    .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx)))
                    .into_any_element(),
            )
        } else if self.show_hint && !focused && !self.disabled {
            Some(
                div()
                    .px(dp(8.0))
                    .md(md::type_::BODY_SMALL)
                    .text_color(md::c(scheme.on_surface_variant))
                    .child("Ctrl K")
                    .into_any_element(),
            )
        } else {
            None
        };
        let planes = md::planes();
        let border = if focused { md::c(scheme.primary) } else { gpui::transparent_black() };
        let lit = self.hovered && !self.disabled && !focused;
        let field = div();
        let field = if self.table {
            field.bg(md::c(planes.slab)).shadow(standing(
                THROW_KEY,
                LIP,
                md::c(planes.lip),
                md::c(planes.shadow),
            ))
        } else {
            field.bg(md::c(if lit {
                scheme.surface_container_highest
            } else {
                scheme.surface_container_high
            }))
        };
        let height = match (self.table, self.large) {
            (true, _) => 40.0,
            (false, true) => 52.0,
            (false, false) => 44.0,
        };
        field
            .id(self.id.clone())
            .relative()
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle(cx))
            .tab_stop(!self.disabled)
            .cursor(if self.disabled { CursorStyle::Arrow } else { CursorStyle::IBeam })
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::submit))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_hover(cx.listener(|this, hovering: &bool, _, cx| {
                if this.hovered != *hovering {
                    this.hovered = *hovering;
                    cx.notify();
                }
            }))
            .h(dp(height))
            .w_full()
            .max_w(dp(SEARCH_FIELD_MAX_W))
            .flex()
            .items_center()
            .gap(dp(10.0))
            .pl(dp(13.0))
            .pr(dp(6.0))
            .rounded(dp(KEY))
            .border_2()
            .border_color(border)
            .md(md::type_::BODY_MEDIUM)
            .text_size(dp(15.0))
            .children(leading.map(|leading| div().relative().flex_none().child(leading)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(TextElement { input: cx.entity() }),
            )
            .children(trailing.map(|t| div().relative().flex_none().child(t)))
    }
}

impl Focusable for SearchField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_masked_field_shows_one_dot_per_character_and_maps_positions_back() {
        let secret = "pàss🙂";
        let shown = shown_text(secret, true);
        assert_eq!(shown.chars().count(), 5);
        assert!(shown.chars().all(|c| c == MASK));
        assert_eq!(shown_text(secret, false), secret);
        // Every character boundary of the real text has its place among the dots, and goes back the same.
        for (at, _) in secret.char_indices().chain(std::iter::once((secret.len(), ' '))) {
            let shown_at = to_display(secret, at, true);
            assert_eq!(from_display(secret, shown_at, true), at);
        }
        // A point halfway through a dot falls on the character that starts it.
        assert_eq!(from_display(secret, 1, true), 0);
        assert_eq!(to_display(secret, 3, false), 3);
    }

    #[test]
    fn the_debug_of_a_masked_field_never_holds_the_text() {
        let described = describe("hunter2-segreta", true);
        assert!(!described.contains("hunter2"), "{described}");
        assert!(described.contains("15"));
        assert!(describe("Neon", false).contains("Neon"));
    }

    #[test]
    fn what_is_typed_passes_the_filter_and_the_limit() {
        fn handle(text: &str) -> String {
            text.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>().to_lowercase()
        }
        assert_eq!(admitted("Ciao Mondo!", Some(handle), None, 0), "ciaomondo");
        assert_eq!(admitted("abcdef", None, Some(4), 1), "abc");
        assert_eq!(admitted("abc", None, Some(4), 4), "");
        assert_eq!(admitted("a\nb", None, None, 0), "a\nb");
    }
}
