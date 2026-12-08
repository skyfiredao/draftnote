use super::style::color;
use super::*;
use crate::appearance::{Color, Palette};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::input::{
    RangeDecoration, RangeDecorationCollection, RangeDecorationStyle,
};
use gpui_kit::{BoxShadow, Edges, FontWeight, HighlightStyle, point, relative};

fn revision_date(iso: &str) -> String {
    let Ok(date) = chrono::DateTime::parse_from_rfc3339(iso) else {
        return iso.to_owned();
    };
    #[cfg(target_os = "macos")]
    let formatted = native_date::format(date.timestamp_millis() as f64 / 1000.);
    #[cfg(target_os = "windows")]
    let formatted = native_date::format(&date.with_timezone(&chrono::Local));
    match formatted {
        Ok(date) => date,
        Err(error) => {
            eprintln!("History date: {error}");
            iso.to_owned()
        }
    }
}

#[cfg(target_os = "macos")]
mod native_date {
    use std::ffi::{CStr, c_char, c_void};

    const UTF8: u32 = 0x0800_0100;
    type Object = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: Object);
        fn CFLocaleCopyPreferredLanguages() -> Object;
        fn CFArrayGetCount(array: Object) -> isize;
        fn CFArrayGetValueAtIndex(array: Object, index: isize) -> Object;
        fn CFLocaleCreate(allocator: Object, identifier: Object) -> Object;
        fn CFStringCreateWithCString(
            allocator: Object,
            text: *const c_char,
            encoding: u32,
        ) -> Object;
        fn CFStringGetCString(value: Object, buffer: *mut c_char, size: isize, encoding: u32)
        -> u8;
        fn CFDateFormatterCreateDateFormatFromTemplate(
            allocator: Object,
            template: Object,
            options: usize,
            locale: Object,
        ) -> Object;
        fn CFDateFormatterCreate(
            allocator: Object,
            locale: Object,
            date_style: isize,
            time_style: isize,
        ) -> Object;
        fn CFDateFormatterSetFormat(formatter: Object, format: Object);
        fn CFDateFormatterCreateStringWithAbsoluteTime(
            allocator: Object,
            formatter: Object,
            time: f64,
        ) -> Object;
    }

    struct Owned(Object);

    impl Owned {
        fn new(value: Object) -> Result<Self, String> {
            if value.is_null() {
                Err("Native date formatter allocation failed".into())
            } else {
                Ok(Self(value))
            }
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    pub(super) fn format(unix_seconds: f64) -> Result<String, String> {
        unsafe {
            let allocator = std::ptr::null();
            let languages = Owned::new(CFLocaleCopyPreferredLanguages())?;
            if CFArrayGetCount(languages.0) == 0 {
                return Err("Native history date has no preferred language".into());
            }
            let locale = Owned::new(CFLocaleCreate(
                allocator,
                CFArrayGetValueAtIndex(languages.0, 0),
            ))?;
            let template = Owned::new(CFStringCreateWithCString(
                allocator,
                c"yMdjms".as_ptr(),
                UTF8,
            ))?;
            let pattern = Owned::new(CFDateFormatterCreateDateFormatFromTemplate(
                allocator, template.0, 0, locale.0,
            ))?;
            let formatter = Owned::new(CFDateFormatterCreate(allocator, locale.0, 0, 0))?;
            CFDateFormatterSetFormat(formatter.0, pattern.0);

            let result = Owned::new(CFDateFormatterCreateStringWithAbsoluteTime(
                allocator,
                formatter.0,
                unix_seconds - 978_307_200.,
            ))?;
            let mut buffer = [0 as c_char; 512];
            if CFStringGetCString(result.0, buffer.as_mut_ptr(), 512, UTF8) == 0 {
                return Err("Native history date exceeds UTF-8 buffer".into());
            }

            CStr::from_ptr(buffer.as_ptr())
                .to_str()
                .map(|date| date.replace(['\u{202f}', '\u{a0}'], " "))
                .map_err(|error| format!("Native history date UTF-8: {error}"))
        }
    }
}

#[cfg(target_os = "windows")]
mod native_date {
    use chrono::{Datelike, Timelike};

    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDateFormatEx(
            locale: *const u16,
            flags: u32,
            date: *const SystemTime,
            format: *const u16,
            output: *mut u16,
            capacity: i32,
            calendar: *const u16,
        ) -> i32;
        fn GetTimeFormatEx(
            locale: *const u16,
            flags: u32,
            time: *const SystemTime,
            format: *const u16,
            output: *mut u16,
            capacity: i32,
        ) -> i32;
    }

    fn localized(call: impl Fn(*mut u16, i32) -> i32) -> Result<String, String> {
        let size = call(std::ptr::null_mut(), 0);
        if size <= 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let capacity = usize::try_from(size).map_err(|error| error.to_string())?;
        let mut output = vec![0u16; capacity];
        let written = call(output.as_mut_ptr(), size);
        if written <= 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let length = usize::try_from(written - 1).map_err(|error| error.to_string())?;
        let text = output
            .get(..length)
            .ok_or("Native history date exceeds buffer")?;
        String::from_utf16(text).map_err(|error| error.to_string())
    }

    pub(super) fn format(date: &chrono::DateTime<chrono::Local>) -> Result<String, String> {
        let field = |value: u32| u16::try_from(value).map_err(|error| error.to_string());
        let time = SystemTime {
            year: u16::try_from(date.year()).map_err(|error| error.to_string())?,
            month: field(date.month())?,
            day_of_week: field(date.weekday().num_days_from_sunday())?,
            day: field(date.day())?,
            hour: field(date.hour())?,
            minute: field(date.minute())?,
            second: field(date.second())?,
            milliseconds: 0,
        };
        let date = localized(|output, capacity| unsafe {
            GetDateFormatEx(
                std::ptr::null(),
                1,
                &time,
                std::ptr::null(),
                output,
                capacity,
                std::ptr::null(),
            )
        })?;
        let time = localized(|output, capacity| unsafe {
            GetTimeFormatEx(
                std::ptr::null(),
                0,
                &time,
                std::ptr::null(),
                output,
                capacity,
            )
        })?;
        Ok(format!("{date} {time}"))
    }
}

pub(super) struct HistoryForm {
    id: String,
    revisions: Vec<crate::app::Revision>,
    page: i64,
    done: bool,
    loading: bool,
    restoring: bool,
    selected: Option<usize>,
    epoch: u64,
    message: String,
    pub(super) diff: Entity<EditorState>,
    diff_text: TextDecorationCollection,
    diff_rows: RangeDecorationCollection,
    focus: FocusHandle,
    scroll: gpui_kit::ScrollHandle,
    task: Option<Task<()>>,
    selection_task: Option<Task<()>>,
}

impl HistoryForm {
    fn set_diff(&self, body: String, dark: bool, window: &mut Window, cx: &mut gpui_kit::App) {
        let p = Palette::for_dark(dark);
        let empty = body == "No changes in this version.";
        let mut text = Vec::new();
        let mut rows = Vec::new();
        let mut offset = 0;
        for line in body.split('\n') {
            let range = offset..offset + line.len();
            let (foreground, background) = if line.starts_with("+ ") {
                (p.diff_add_fg, Some(p.diff_add_bg))
            } else if line.starts_with("- ") {
                (p.diff_del_fg, Some(p.diff_del_bg))
            } else if line == "⋯" {
                (p.text_muted, Some(p.hover))
            } else if empty {
                (p.text_muted, None)
            } else {
                (p.text, None)
            };
            text.push(TextDecoration::new(
                range.clone(),
                HighlightStyle {
                    color: Some(color(foreground)),
                    ..Default::default()
                },
            ));
            if let Some(background) = background {
                rows.push(
                    RangeDecoration::new(range)
                        .with_style(RangeDecorationStyle::LineFill)
                        .with_color(color(background.over_rgb(p.search_input_bg.rgb))),
                );
            }
            offset += line.len() + 1;
        }
        self.diff.update(cx, |editor, cx| {
            editor.set_content_padding(
                Edges {
                    top: px(if empty { 20. } else { 8. }),
                    bottom: px(if empty { 20. } else { 8. }),
                    left: px(if empty { 12. } else { 10. }),
                    right: px(if empty { 12. } else { 10. }),
                },
                cx,
            );
            editor.set_value(body, window, cx);
        });
        self.diff_text.set(text, cx);
        self.diff_rows.set(rows, cx);
    }
}

impl NotesWindow {
    pub(super) fn open_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_tag(window, cx);
        if self.flush_current(cx).is_err() {
            return;
        }
        let Some(note) = &self.current else {
            return;
        };
        let diff = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language("plain")
                .soft_wrap(true)
                .line_number(false)
                .folding(false)
                .scroll_beyond_last_line(Some(0))
                .default_value("");
            state.set_content_padding(
                Edges {
                    top: px(8.),
                    right: px(10.),
                    bottom: px(8.),
                    left: px(10.),
                },
                cx,
            );
            state.set_body_line_height(px(18.), cx);
            state.set_gutter_layout(px(0.), px(0.), px(0.), px(0.), px(0.), cx);
            state.set_readonly(true, cx);
            state
        });
        let (diff_text, diff_rows) = diff.update(cx, |editor, cx| {
            (
                editor.create_decorations_collection(Vec::new(), cx),
                editor.create_range_decorations_collection(Vec::new(), cx),
            )
        });
        self.history = Some(HistoryForm {
            id: note.id.clone(),
            revisions: Vec::new(),
            page: 0,
            done: false,
            loading: false,
            restoring: false,
            selected: None,
            epoch: 0,
            message: String::new(),
            diff,
            diff_text,
            diff_rows,
            focus: cx.focus_handle(),
            scroll: gpui_kit::ScrollHandle::new(),
            task: None,
            selection_task: None,
        });
        if let Some(history) = &self.history {
            window.focus(&history.focus, cx);
        }
        self.load_history(window, cx);
    }

    fn load_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(history) = self.history.as_mut() else {
            return;
        };
        if history.loading || history.done || history.restoring {
            return;
        }
        history.loading = true;
        let id = history.id.clone();
        let page = history.page + 1;
        let backend = self.backend.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    backend
                        .runtime()
                        .block_on(backend.revision_list(id, page, 30))
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, _, cx| {
                if let Some(history) = v.history.as_mut() {
                    history.loading = false;
                    match result {
                        Ok(revisions) => {
                            history.page = page;
                            history.done = revisions.len() < 30;
                            history.revisions.extend(revisions);
                        }
                        Err(error) => {
                            history.done = true;
                            history.message = format!("History failed: {error}");
                        }
                    }
                }
                cx.notify();
            }) {
                eprintln!("History window: {error}");
            }
        });
        if let Some(history) = self.history.as_mut() {
            history.task = Some(task);
        }
        cx.notify();
    }

    fn select_revision(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(history) = self.history.as_mut() else {
            return;
        };
        let Some(revision) = history.revisions.get(index) else {
            return;
        };
        let sha = revision.sha.clone();
        let previous = history.revisions.get(index + 1).map(|r| r.sha.clone());
        let id = history.id.clone();
        history.selected = Some(index);
        history.epoch += 1;
        let epoch = history.epoch;
        history.set_diff(String::new(), self.dark, window, cx);
        window.focus(&history.focus, cx);
        let backend = self.backend.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    backend.runtime().block_on(async {
                        let current = backend.revision_body(id.clone(), sha).await?;
                        let previous = match previous {
                            Some(sha) => backend.revision_body(id, sha).await?,
                            None => String::new(),
                        };
                        let lines = crate::history::body_diff(&previous, &current);
                        Ok::<_, String>(if lines.is_empty() {
                            "No changes in this version.".into()
                        } else {
                            lines.join("\n")
                        })
                    })
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, window, cx| {
                if let Some(history) = v.history.as_mut() {
                    if history.epoch != epoch {
                        return;
                    }
                    match result {
                        Ok(body) => history.set_diff(body, v.dark, window, cx),
                        Err(error) => {
                            history.set_diff(format!("Diff failed: {error}"), v.dark, window, cx)
                        }
                    }
                }
                cx.notify();
            }) {
                eprintln!("History selection window: {error}");
            }
        });
        if let Some(history) = self.history.as_mut() {
            history.selection_task = Some(task);
        }
        cx.notify();
    }

    fn restore_revision(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(history) = self.history.as_mut() else {
            return;
        };
        if history.restoring {
            return;
        }
        let Some(revision) = history.selected.and_then(|i| history.revisions.get(i)) else {
            return;
        };
        let sha = revision.sha.clone();
        let id = history.id.clone();
        history.restoring = true;
        history.message = "Restoring…".into();
        let backend = self.backend.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let next = id.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    backend
                        .runtime()
                        .block_on(backend.restore_revision(id, sha))
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, window, cx| {
                match result {
                    Ok(()) => {
                        v.history = None;
                        v.reload(window, cx);
                        v.open_note(next, window, cx);
                    }
                    Err(error) => {
                        if let Some(history) = v.history.as_mut() {
                            history.restoring = false;
                            history.message = format!("Restore failed: {error}");
                        }
                    }
                }
                cx.notify();
            }) {
                eprintln!("History restore window: {error}");
            }
        });
        if let Some(history) = self.history.as_mut() {
            history.task = Some(task);
        }
        cx.notify();
    }

    fn close_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.history.as_ref().is_some_and(|h| h.restoring) {
            return;
        }
        self.history = None;
        if let Some(note) = self.current.as_ref() {
            self.open_note(note.id.clone(), window, cx);
        }
        self.reload(window, cx);
        cx.notify();
    }

    pub(super) fn render_history(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(history) = &self.history else {
            return div().into_any_element();
        };
        let p = Palette::for_dark(self.dark);
        let rows = history
            .revisions
            .iter()
            .enumerate()
            .map(|(index, revision)| {
                let date = revision_date(&revision.date);
                let title = format!(
                    "{date} {}",
                    revision.sha.chars().take(7).collect::<String>()
                );
                let selected = history.selected == Some(index);
                BaseButton::new(("revision", index))
                    .accessibility_label(title.clone())
                    .child(div().w_full().truncate().child(title))
                    .w_full()
                    .justify_start()
                    .px(px(10.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(color(p.border))
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(color(if selected {
                        p.list_selected_text
                    } else {
                        p.text
                    }))
                    .when(selected, |row| row.bg(color(p.list_selected)))
                    .when(!selected, |row| {
                        row.hover(move |style| style.bg(color(p.hover)))
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, _, w, cx| v.select_revision(index, w, cx)))
            });
        let list = div()
            .id("history-list")
            .track_focus(&history.focus)
            .w(px(280.))
            .flex_shrink_0()
            .h_full()
            .border_1()
            .border_color(color(p.border))
            .rounded(px(6.))
            .overflow_y_scroll()
            .track_scroll(&history.scroll)
            .children(rows)
            .on_scroll(cx.listener(|v, _: &gpui_kit::ScrollEvent, window, cx| {
                if v.history
                    .as_ref()
                    .is_some_and(|h| h.scroll.bottom_item() + 2 >= h.revisions.len())
                {
                    v.load_history(window, cx);
                }
            }))
            .on_key_down(
                cx.listener(|v, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if ["up", "down"].contains(&event.keystroke.key.as_str()) {
                        if let Some(h) = v.history.as_ref() {
                            if !h.revisions.is_empty() {
                                let index = h
                                    .selected
                                    .map(|i| {
                                        if event.keystroke.key == "up" {
                                            i.saturating_sub(1)
                                        } else {
                                            (i + 1).min(h.revisions.len() - 1)
                                        }
                                    })
                                    .unwrap_or(0);
                                v.select_revision(index, window, cx);
                            }
                        }
                        cx.stop_propagation();
                    } else if event.keystroke.key == "escape" {
                        v.close_history(window, cx);
                        cx.stop_propagation();
                    }
                }),
            );
        div()
            .id("history-backdrop")
            .key_context("DraftnoteHistory")
            .on_action(cx.listener(|v, _: &CloseHistory, w, cx| v.close_history(w, cx)))
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(color(Color::rgba(0, 0.45)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| {
                    v.close_history(w, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(super::geometry::centered_modal(
                div()
                    .id("history-card")
                    .w(px(860.))
                    .max_w(relative(0.94))
                    .h(relative(0.82))
                    .py(px(20.))
                    .px(px(22.))
                    .border_1()
                    .border_color(color(p.border))
                    .rounded(px(10.))
                    .bg(color(p.nav_bg))
                    .text_color(color(p.text))
                    .font_family(fonts::UI)
                    .text_size(px(14.))
                    .shadow(vec![BoxShadow {
                        inset: false,
                        color: color(Color::rgba(0, 0.4)),
                        offset: point(px(0.), px(12.)),
                        blur_radius: px(20.),
                        spread_radius: px(0.),
                    }])
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .mb(px(14.))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .line_height(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("History"),
                            )
                            .child(
                                BaseButton::new("history-close")
                                    .accessibility_label("Close history")
                                    .child("✕")
                                    .text_size(px(16.))
                                    .line_height(px(16.))
                                    .px(px(8.))
                                    .py(px(6.))
                                    .rounded(px(6.))
                                    .text_color(color(p.icon))
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(color(p.hover)))
                                    .disabled(history.restoring)
                                    .on_click(cx.listener(|v, _, w, cx| v.close_history(w, cx))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .gap(px(14.))
                            .child(list)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .overflow_hidden()
                                    .border_1()
                                    .border_color(color(p.border))
                                    .rounded(px(6.))
                                    .bg(color(p.search_input_bg))
                                    .child(
                                        Editor::new(&history.diff)
                                            .readonly(true)
                                            .appearance(false)
                                            .bordered(false)
                                            .aria_label("Revision diff")
                                            .font_family(fonts::CODE_MONO)
                                            .text_size(px(12.))
                                            .line_height(px(18.))
                                            .text_color(color(p.text))
                                            .size_full(),
                                    ),
                            ),
                    )
                    .when(!history.message.is_empty(), |card| {
                        card.child(
                            div()
                                .mt(px(12.))
                                .text_size(px(12.))
                                .child(history.message.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .mt(px(16.))
                            .flex_shrink_0()
                            .child(
                                BaseButton::new("history-restore")
                                    .accessibility_label("Restore this version")
                                    .child("Restore this version")
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .px(px(14.))
                                    .py(px(7.))
                                    .border_1()
                                    .border_color(color(Color::rgba(0, 0.)))
                                    .rounded(px(6.))
                                    .bg(color(p.sel_bg))
                                    .text_color(color(p.sel_text))
                                    .cursor_pointer()
                                    .disabled(history.selected.is_none() || history.restoring)
                                    .when(
                                        history.selected.is_none() || history.restoring,
                                        |button| button.opacity(0.45),
                                    )
                                    .on_click(cx.listener(|v, _, w, cx| v.restore_revision(w, cx))),
                            ),
                    ),
            ))
            .into_any_element()
    }
}
