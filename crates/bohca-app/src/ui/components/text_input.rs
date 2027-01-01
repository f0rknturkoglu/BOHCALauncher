use crate::ui::reach::field_mark;
use crate::ui::theme::{RADIUS_MD, ThemeTokens};
use bohca_core::{ThemeMode, ThemePalette};
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, FocusHandle, Focusable, GlobalElementId, Hsla, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    Role, ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window,
    WindowAppearance, actions, div, fill, hsla, point, prelude::*, px, relative, size,
};
use std::{ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    bohca_text_input,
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
        Enter,
        Up,
        Down,
        WordLeft,
        WordRight,
        WordBackspace,
        Paste,
        Cut,
        Copy,
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("TextInput")),
        KeyBinding::new("ctrl-backspace", WordBackspace, Some("TextInput")),
        KeyBinding::new("delete", Delete, Some("TextInput")),
        KeyBinding::new("left", Left, Some("TextInput")),
        KeyBinding::new("right", Right, Some("TextInput")),
        KeyBinding::new("ctrl-left", WordLeft, Some("TextInput")),
        KeyBinding::new("ctrl-right", WordRight, Some("TextInput")),
        KeyBinding::new("up", Up, Some("TextInput")),
        KeyBinding::new("down", Down, Some("TextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("TextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("TextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("TextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("TextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("TextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("TextInput")),
        KeyBinding::new("home", Home, Some("TextInput")),
        KeyBinding::new("end", End, Some("TextInput")),
        KeyBinding::new("enter", Enter, Some("TextInput")),
    ]);
}

type ChangeCallback = Box<dyn Fn(&str, &mut Window, &mut Context<TextInput>) + 'static>;
type SubmitCallback = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;

pub struct TextInput {
    focus_handle: FocusHandle,
    content: String,
    /// The name of the text shown while nothing is typed.
    placeholder: &'static str,
    masked: bool,
    borderless: bool,
    multiline: bool,
    min_lines: usize,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_lines: Vec<(Range<usize>, ShapedLine)>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll_x: Pixels,
    is_selecting: bool,
    on_change: Option<ChangeCallback>,
    on_submit: Option<SubmitCallback>,
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: &'static str) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_stop(true),
            content: String::new(),
            placeholder,
            masked: false,
            borderless: false,
            multiline: false,
            min_lines: 1,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_lines: Vec::new(),
            last_bounds: None,
            scroll_x: px(0.0),
            is_selecting: false,
            on_change: None,
            on_submit: None,
        }
    }

    pub fn masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self
    }

    pub fn borderless(mut self, borderless: bool) -> Self {
        self.borderless = borderless;
        self
    }

    pub fn multiline(mut self, multiline: bool, min_lines: usize) -> Self {
        self.multiline = multiline;
        self.min_lines = min_lines.max(1);
        self
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.content = text.into();
        let len = self.content.len();
        self.selected_range = len..len;
        self
    }

    pub fn on_change(
        mut self,
        cb: impl Fn(&str, &mut Window, &mut Context<Self>) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(cb));
        self
    }

    /// Called for Enter once the field can be read and changed again: as long as it is busy
    /// with the key, touching it would end BOHCA.
    pub fn on_submit(mut self, cb: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(cb));
        self
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let next = text.into();
        if self.content == next {
            return;
        }
        self.content = next;
        let len = self.content.len();
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    pub fn clear(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.content.clear();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn emit_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = self.on_change.take() {
            let text = self.content.clone();
            cb(&text, window, cx);
            self.on_change = Some(cb);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx);
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx);
        }
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        let cur = self.previous_word_boundary(self.cursor_offset());
        self.move_to(cur, window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        let cur = self.next_word_boundary(self.cursor_offset());
        self.move_to(cur, window, cx);
    }

    fn word_backspace(&mut self, _: &WordBackspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_word_boundary(self.cursor_offset());
            if prev == self.cursor_offset() {
                return;
            }
            self.select_to(prev, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        if !self.multiline || self.last_lines.is_empty() {
            return;
        }
        let cursor = self.cursor_offset();
        if let Some((line_idx, (range, line))) = self
            .last_lines
            .iter()
            .enumerate()
            .find(|(_, (r, _))| cursor >= r.start && cursor <= r.end)
            && line_idx > 0
        {
            let x = line.x_for_index(cursor.saturating_sub(range.start));
            let (prev_range, prev_line) = &self.last_lines[line_idx - 1];
            let local = prev_line.closest_index_for_x(x);
            self.move_to(prev_range.start + local, window, cx);
        }
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        if !self.multiline || self.last_lines.is_empty() {
            return;
        }
        let cursor = self.cursor_offset();
        if let Some((line_idx, (range, line))) = self
            .last_lines
            .iter()
            .enumerate()
            .find(|(_, (r, _))| cursor >= r.start && cursor <= r.end)
            && line_idx + 1 < self.last_lines.len()
        {
            let x = line.x_for_index(cursor.saturating_sub(range.start));
            let (next_range, next_line) = &self.last_lines[line_idx + 1];
            let local = next_line.closest_index_for_x(x);
            self.move_to(next_range.start + local, window, cx);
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
        self.select_to(self.content.len(), window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", window, cx);
        } else if let Some(cb) = self.on_submit.clone() {
            let text = self.content.clone();
            window.defer(cx, move |window, cx| cb(&text, window, cx));
        }
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                return;
            }
            self.select_to(prev, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                return;
            }
            self.select_to(next, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let cleaned = if self.multiline {
                text.replace("\r\n", "\n")
            } else {
                text.replace(['\r', '\n'], " ")
            };
            self.replace_text_in_range(None, &cleaned, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.masked || self.selected_range.is_empty() {
            return;
        }
        if let Some(slice) = self.content.get(self.selected_range.clone()) {
            cx.write_to_clipboard(ClipboardItem::new_string(slice.to_string()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            return;
        }
        if !self.masked
            && let Some(slice) = self.content.get(self.selected_range.clone())
        {
            cx.write_to_clipboard(ClipboardItem::new_string(slice.to_string()));
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.focus(&self.focus_handle, cx);
        let offset = self.index_for_mouse_position(event.position, window);
        if event.click_count >= 2 && !self.masked {
            let start = self.previous_word_boundary(offset);
            let end = self.next_word_boundary(offset);
            self.selected_range = start..end;
            self.selection_reversed = false;
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
        } else if event.modifiers.shift {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let offset = self.index_for_mouse_position(event.position, window);
            self.select_to(offset, window, cx);
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let clamped = self.clamp_boundary(offset);
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let clamped = self.clamp_boundary(offset);
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn clamp_boundary(&self, mut offset: usize) -> usize {
        offset = offset.min(self.content.len());
        while offset > 0 && !self.content.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>, window: &Window) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let Some(bounds) = self.last_bounds else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() || self.last_lines.is_empty() {
            return self.content.len();
        }
        let line_height = window.line_height().max(px(1.0));
        let line_idx = ((position.y - bounds.top()) / line_height).floor().max(0.0) as usize;
        let line_idx = line_idx.min(self.last_lines.len().saturating_sub(1));
        let Some((range, line)) = self.last_lines.get(line_idx) else {
            return self.content.len();
        };
        let local_x = if self.multiline {
            position.x - bounds.left()
        } else {
            position.x - bounds.left() + self.scroll_x
        };
        let local_idx = line.closest_index_for_x(local_x);
        if self.masked {
            let char_idx = line.text[..local_idx.min(line.text.len())].chars().count();
            self.content
                .char_indices()
                .nth(char_idx)
                .map(|(byte_idx, _)| byte_idx)
                .unwrap_or(self.content.len())
        } else {
            self.clamp_boundary(range.start + local_idx)
        }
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
        let offset = self.clamp_boundary(offset);
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn is_word_char(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    fn previous_word_boundary(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        let before = &self.content[..offset];
        let mut iter = before.char_indices().rev().peekable();
        while let Some(&(_, ch)) = iter.peek() {
            if Self::is_word_char(ch) {
                break;
            }
            iter.next();
        }
        let mut start = offset;
        for (idx, ch) in iter {
            if !Self::is_word_char(ch) {
                break;
            }
            start = idx;
        }
        if start == offset {
            before.char_indices().next_back().map_or(0, |(i, _)| i)
        } else {
            start
        }
    }

    fn next_word_boundary(&self, offset: usize) -> usize {
        let offset = self.clamp_boundary(offset);
        let after = &self.content[offset..];
        let mut iter = after.char_indices().peekable();
        while let Some(&(_, ch)) = iter.peek() {
            if !Self::is_word_char(ch) {
                break;
            }
            iter.next();
        }
        while let Some(&(rel, ch)) = iter.peek() {
            if Self::is_word_char(ch) {
                return offset + rel;
            }
            iter.next();
        }
        self.content.len()
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        self.content.get(range).map(str::to_string)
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
        let range = self.range_from_utf16(&range_utf16);
        self.selected_range = self.clamp_boundary(range.start)..self.clamp_boundary(range.end);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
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
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end).max(start);

        let sanitized: String = if self.multiline {
            new_text.replace("\r\n", "\n")
        } else {
            new_text.replace(['\r', '\n'], "")
        };

        self.content.replace_range(start..end, &sanitized);
        let next_pos = start + sanitized.len();
        self.selected_range = next_pos..next_pos;
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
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
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end).max(start);

        self.content.replace_range(start..end, new_text);
        if !new_text.is_empty() {
            self.marked_range = Some(start..start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| start + new_text.len()..start + new_text.len());
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let line_height = window.line_height();
        let (line_idx, line_range, line) = self
            .last_lines
            .iter()
            .enumerate()
            .find(|(_, (r, _))| range.start >= r.start && range.start <= r.end)
            .map(|(idx, (r, l))| (idx, r, l))?;
        let y_top = bounds.top() + line_height * (line_idx as f32);
        let start_local = range.start.saturating_sub(line_range.start);
        let end_local = range
            .end
            .min(line_range.end)
            .saturating_sub(line_range.start);
        Some(Bounds::from_corners(
            point(bounds.left() + line.x_for_index(start_local), y_top),
            point(
                bounds.left() + line.x_for_index(end_local),
                y_top + line_height,
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let _ = self.last_bounds?.localize(&point)?;
        let utf8_idx = self.index_for_mouse_position(point, window);
        Some(self.offset_to_utf16(utf8_idx))
    }
}

struct TextElement {
    input: Entity<TextInput>,
    accent: Hsla,
    muted: Hsla,
    selection_bg: Hsla,
}

struct PrepaintState {
    lines: Vec<(Range<usize>, ShapedLine)>,
    cursors: Vec<PaintQuad>,
    selections: Vec<PaintQuad>,
    next_scroll_x: Pixels,
}

fn line_ranges(text: &str) -> Vec<Range<usize>> {
    if text.is_empty() {
        return std::iter::once(0..0).collect();
    }
    let mut ranges = Vec::new();
    let mut start = 0;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            ranges.push(start..idx);
            start = idx + 1;
        }
    }
    ranges.push(start..text.len());
    ranges
}

fn wrap_line_ranges(
    text: &str,
    font: &gpui::Font,
    font_size: Pixels,
    color: Hsla,
    max_width: Pixels,
    window: &mut Window,
) -> Vec<Range<usize>> {
    let hard = line_ranges(text);
    if max_width <= px(48.0) {
        return hard;
    }
    let mut wrapped = Vec::with_capacity(hard.len());
    for range in hard {
        if range.is_empty() {
            wrapped.push(range);
            continue;
        }
        let mut seg_start = range.start;
        while seg_start < range.end {
            let slice: SharedString = text[seg_start..range.end].to_string().into();
            let run = TextRun {
                len: slice.len(),
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(slice, font_size, &[run], None);
            if shaped.width <= max_width {
                wrapped.push(seg_start..range.end);
                break;
            }
            let raw_split = shaped.closest_index_for_x(max_width).max(1);
            let mut split_rel = raw_split.min(range.end - seg_start);
            while split_rel > 0 && !text.is_char_boundary(seg_start + split_rel) {
                split_rel -= 1;
            }
            if split_rel == 0 {
                split_rel = text[seg_start..range.end]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            }
            // Prefer breaking cleanly on whitespace if reasonably close.
            if let Some(ws) = text[seg_start..seg_start + split_rel].rfind(' ')
                && ws > 0
            {
                split_rel = ws + 1;
            }
            wrapped.push(seg_start..seg_start + split_rel);
            seg_start += split_rel;
        }
    }
    if wrapped.is_empty() {
        wrapped.push(0..0);
    }
    wrapped
}

fn masked_offset_for_byte(content: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(content.len());
    let char_count = content
        .char_indices()
        .take_while(|(idx, _)| *idx < clamped)
        .count();
    char_count * '\u{2022}'.len_utf8()
}

impl Element for TextElement {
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
        let input = self.input.read(cx);
        let line_count = if input.multiline {
            input.last_lines.len().max(input.min_lines)
        } else {
            1
        };
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = (window.line_height() * (line_count as f32)).into();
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
        let content_empty = input.content.is_empty();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let masked = input.masked;
        let multiline = input.multiline;
        let marked_range = input.marked_range.clone();
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();

        if content_empty {
            let placeholder = SharedString::from(bohca_core::i18n::text(input.placeholder));
            let run = TextRun {
                len: placeholder.len(),
                font: style.font(),
                color: self.muted,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window
                .text_system()
                .shape_line(placeholder, font_size, &[run], None);
            let cursor_quad = fill(
                Bounds::new(
                    point(bounds.left(), bounds.top()),
                    size(px(1.5), line_height),
                ),
                self.accent,
            );
            return PrepaintState {
                lines: vec![(0..0, shaped)],
                cursors: vec![cursor_quad],
                selections: Vec::new(),
                next_scroll_x: px(0.0),
            };
        }

        let display_full: String = if masked {
            "\u{2022}".repeat(input.content.chars().count())
        } else {
            input.content.clone()
        };

        let ranges = if multiline && !masked {
            wrap_line_ranges(
                &display_full,
                &style.font(),
                font_size,
                style.color,
                bounds.size.width,
                window,
            )
        } else {
            std::iter::once(0..display_full.len()).collect()
        };

        let (sel_start, sel_end, cursor_disp) = if masked {
            (
                masked_offset_for_byte(&input.content, selected_range.start),
                masked_offset_for_byte(&input.content, selected_range.end),
                masked_offset_for_byte(&input.content, cursor),
            )
        } else {
            (selected_range.start, selected_range.end, cursor)
        };

        let mut next_scroll_x = if multiline { px(0.0) } else { input.scroll_x };
        let mut lines = Vec::with_capacity(ranges.len());
        let mut cursors = Vec::new();
        let mut selections = Vec::new();

        for (line_idx, range) in ranges.into_iter().enumerate() {
            let slice = display_full.get(range.clone()).unwrap_or("");
            let display_slice: SharedString = slice.to_string().into();
            let run = TextRun {
                len: display_slice.len(),
                font: style.font(),
                color: style.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };

            let runs = if !masked
                && let Some(marked) = marked_range.as_ref()
                && marked.end > range.start
                && marked.start < range.end
            {
                let m_start = marked.start.max(range.start) - range.start;
                let m_end = marked.end.min(range.end) - range.start;
                vec![
                    TextRun {
                        len: m_start,
                        ..run.clone()
                    },
                    TextRun {
                        len: m_end.saturating_sub(m_start),
                        underline: Some(UnderlineStyle {
                            color: Some(run.color),
                            thickness: px(1.0),
                            wavy: false,
                        }),
                        ..run.clone()
                    },
                    TextRun {
                        len: display_slice.len().saturating_sub(m_end),
                        ..run
                    },
                ]
                .into_iter()
                .filter(|r| r.len > 0)
                .collect()
            } else {
                vec![run]
            };

            let shaped = window
                .text_system()
                .shape_line(display_slice, font_size, &runs, None);
            if !multiline {
                let cursor_local = shaped.x_for_index(cursor_disp.saturating_sub(range.start));
                let avail_w = bounds.size.width.max(px(16.0));
                if shaped.width <= avail_w {
                    next_scroll_x = px(0.0);
                } else {
                    let margin = px(12.0).min(avail_w * 0.25);
                    if cursor_local < next_scroll_x + margin {
                        next_scroll_x = (cursor_local - margin).max(px(0.0));
                    } else if cursor_local > next_scroll_x + avail_w - margin {
                        next_scroll_x = (cursor_local - avail_w + margin).max(px(0.0));
                    }
                    let max_scroll = (shaped.width - avail_w + px(4.0)).max(px(0.0));
                    next_scroll_x = next_scroll_x.min(max_scroll);
                }
            }
            let y_top = bounds.top() + line_height * (line_idx as f32);

            if sel_start == sel_end {
                if cursor_disp >= range.start && cursor_disp <= range.end {
                    let cx_pos = shaped.x_for_index(cursor_disp - range.start) - next_scroll_x;
                    cursors.push(fill(
                        Bounds::new(
                            point(bounds.left() + cx_pos, y_top),
                            size(px(1.5), line_height),
                        ),
                        self.accent,
                    ));
                }
            } else if sel_end > range.start && sel_start < range.end {
                let s0 = sel_start.max(range.start) - range.start;
                let s1 = sel_end.min(range.end) - range.start;
                if s1 > s0 {
                    let x0 = (shaped.x_for_index(s0) - next_scroll_x).max(px(0.0));
                    let x1 = (shaped.x_for_index(s1) - next_scroll_x).min(bounds.size.width);
                    if x1 > x0 {
                        selections.push(fill(
                            Bounds::from_corners(
                                point(bounds.left() + x0, y_top),
                                point(bounds.left() + x1, y_top + line_height),
                            ),
                            self.selection_bg,
                        ));
                    }
                }
            }

            lines.push((range, shaped));
        }

        PrepaintState {
            lines,
            cursors,
            selections,
            next_scroll_x,
        }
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
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        for sel in prepaint.selections.drain(..) {
            window.paint_quad(sel);
        }
        let line_height = window.line_height();
        let next_scroll_x = prepaint.next_scroll_x;
        let mut stored_lines = Vec::with_capacity(prepaint.lines.len());
        for (idx, (range, line)) in prepaint.lines.drain(..).enumerate() {
            let origin = point(
                bounds.left() - next_scroll_x,
                bounds.top() + line_height * (idx as f32),
            );
            let _ = line.paint(origin, line_height, gpui::TextAlign::Left, None, window, cx);
            stored_lines.push((range, line));
        }

        if focus_handle.is_focused(window) {
            for cursor in prepaint.cursors.drain(..) {
                window.paint_quad(cursor);
            }
        }

        self.input.update(cx, |input, _cx| {
            input.last_lines = stored_lines;
            input.last_bounds = Some(bounds);
            input.scroll_x = next_scroll_x;
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<ThemeTokens>().copied().unwrap_or_else(|| {
            ThemeTokens::resolve(
                ThemeMode::Dark,
                ThemePalette::Default,
                WindowAppearance::Dark,
            )
        });
        let focused = self.focus_handle.is_focused(window);
        let border_color = if focused {
            theme.focus_ring
        } else {
            theme.border
        };
        let selection_bg = hsla(theme.accent.h, theme.accent.s, theme.accent.l, 0.25);

        div()
            .flex()
            .items_center()
            .w_full()
            .id(("text-field", cx.entity_id()))
            .role(if self.masked {
                Role::PasswordInput
            } else {
                Role::TextInput
            })
            .aria_label(bohca_core::i18n::text(self.placeholder))
            .when(!self.masked, |d| d.aria_value(self.content.clone()))
            .key_context("TextInput")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::word_backspace))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .when(!self.borderless, |d| {
                d.bg(theme.extreme_bg)
                    .border_1()
                    .border_color(border_color)
                    .when(!focused, |d| {
                        let hover = theme.border_hover;
                        d.hover(move |s| s.border_color(hover))
                    })
                    .rounded(RADIUS_MD)
                    .px(px(10.0))
                    .py(px(6.0))
            })
            .when(self.borderless, |d| d.px(px(2.0)).py(px(2.0)))
            .text_size(px(13.0))
            .line_height(px(19.0))
            .text_color(theme.text)
            .overflow_hidden()
            .when(focused, |d| d.child(field_mark()))
            .child(TextElement {
                input: cx.entity(),
                accent: theme.accent,
                muted: theme.text_muted,
                selection_bg,
            })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
