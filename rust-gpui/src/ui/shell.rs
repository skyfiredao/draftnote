use super::icons::{Icon, icon};
use super::style::color;
use super::*;
use crate::appearance::{Color, Palette, metrics};
use gpui_kit::component::Sizable;
use gpui_kit::{AnyElement, FontWeight, SharedString, relative};

gpui_kit::actions!(draftnote, [DismissShellPopup]);

#[derive(Clone)]
pub(super) enum PopupKind {
    Import,
    Export(String),
    Note(NoteMeta),
}

#[derive(Clone)]
pub(super) struct PopupState {
    kind: PopupKind,
    position: gpui_kit::Point<gpui_kit::Pixels>,
}

#[derive(Clone)]
enum Command {
    Import(bool),
    Export(String, &'static str),
    Note(String, &'static str),
}

struct PopupItem {
    label: String,
    command: Command,
    danger: bool,
}

fn control(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
) -> gpui_kit::base::Button {
    gpui_kit::base::Button::new(id)
        .role(gpui_kit::Role::Button)
        .accessibility_label(label)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(color(palette.icon))
        .hover(move |style| style.bg(color(palette.hover)))
}

impl NotesWindow {
    fn shell_modal_open(&self) -> bool {
        self.settings.is_some() || self.history.is_some()
    }

    fn shell_popup(
        &mut self,
        kind: PopupKind,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.shell_modal_open() {
            return;
        }
        self.popup = Some(PopupState { kind, position });
        self.context_open = true;
        cx.notify();
    }

    fn shell_dismiss_popup(&mut self, cx: &mut Context<Self>) {
        self.popup = None;
        self.context_open = false;
        cx.notify();
    }

    fn shell_nav_row(
        &self,
        key: String,
        label: String,
        glyph: Option<Icon>,
        muted: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.view == key;
        let export_view = key.clone();
        let foreground = if active {
            Color::rgb(0xffffff)
        } else if muted {
            palette.nav_icon_muted
        } else {
            palette.nav_icon_accent
        };
        div()
            .id(SharedString::from(format!("nav-{key}")))
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(label.clone())
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(6.))
            .text_size(px(metrics::NAV_FONT_SIZE))
            .line_height(relative(1.2))
            .text_color(color(if active {
                Color::rgb(0xffffff)
            } else {
                palette.text
            }))
            .cursor_pointer()
            .when(active, |row| {
                row.bg(color(palette.nav_icon_accent))
                    .font_weight(FontWeight::MEDIUM)
            })
            .when(!active, |row| {
                row.hover(move |s| s.bg(color(palette.hover)))
            })
            .when_some(glyph, |row, glyph| {
                row.child(icon(glyph, color(foreground), 16.))
            })
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .on_click(cx.listener(move |v, _, window, cx| {
                if v.shell_modal_open() {
                    return;
                }
                v.shell_dismiss_popup(cx);
                v.view = key.clone();
                v.selected.clear();
                window.focus(&v.nav_focus, cx);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, event: &gpui_kit::MouseDownEvent, _, cx| {
                    v.shell_popup(PopupKind::Export(export_view.clone()), event.position, cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    fn shell_navigation(
        &self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tags: BTreeSet<_> = self
            .notes
            .iter()
            .filter(|n| !n.trashed)
            .flat_map(|n| n.tags.iter().cloned())
            .collect();
        let import_bounds = Rc::new(RefCell::new(None::<gpui_kit::Bounds<gpui_kit::Pixels>>));
        let measured_import_bounds = import_bounds.clone();
        let bottom_row = |id, label: &'static str, glyph| {
            control(id, label, palette)
                .w_full()
                .justify_start()
                .gap(px(10.))
                .px(px(12.))
                .py(px(7.))
                .text_size(px(metrics::NAV_FONT_SIZE))
                .line_height(relative(1.2))
                .text_color(color(palette.text))
                .child(icon(glyph, color(palette.nav_icon_accent), 16.))
                .child(label)
        };
        div()
            .id("navigation")
            .track_focus(&self.nav_focus)
            .role(gpui_kit::Role::ListBox)
            .aria_label("Navigation")
            .w(px(self.panels.navigation))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(8.))
            .pb(px(8.))
            .bg(color(palette.nav_bg))
            .overflow_y_scroll()
            .on_key_down(
                cx.listener(|v, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if v.shell_modal_open() || v.popup.is_some() {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "down" => {
                            v.navigate_nav(1, window, cx);
                            cx.stop_propagation();
                        }
                        "up" => {
                            v.navigate_nav(-1, window, cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                }),
            )
            .child(
                div()
                    .h(px(45.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(4.))
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color(palette.nav_icon_accent))
                    .child(super::lettering::logo(color(palette.logo_disc), window))
                    .child(super::lettering::label(
                        "DraftNote",
                        16.,
                        0.32,
                        19.,
                        color(palette.nav_icon_accent),
                        window,
                    )),
            )
            .child(self.shell_nav_row(
                "all".into(),
                "All Notes".into(),
                Some(Icon::AllNotes),
                false,
                palette,
                cx,
            ))
            .child(self.shell_nav_row(
                "trash".into(),
                "Trash".into(),
                Some(Icon::Trash),
                false,
                palette,
                cx,
            ))
            .child(
                div()
                    .mt(px(34.))
                    .mb(px(6.))
                    .mx(px(-8.))
                    .px(px(20.))
                    .py(px(6.))
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(relative(1.2))
                    .bg(color(palette.tag_header_bg))
                    .text_color(color(palette.tag_header_text))
                    .child(super::lettering::label(
                        "TAGS",
                        11.,
                        0.88,
                        13.,
                        color(palette.tag_header_text),
                        window,
                    )),
            )
            .children(
                tags.into_iter().map(|tag| {
                    self.shell_nav_row(format!("tag:{tag}"), tag, None, false, palette, cx)
                }),
            )
            .child(self.shell_nav_row(
                "untagged".into(),
                "Untagged".into(),
                Some(Icon::Untagged),
                true,
                palette,
                cx,
            ))
            .child(div().flex_1().min_h(px(12.)))
            .child(
                bottom_row("import-notes", "Import Notes", Icon::Import)
                    .relative()
                    .child(
                        gpui_kit::canvas(
                            move |bounds, _, _| {
                                *measured_import_bounds.borrow_mut() = Some(bounds);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(bounds) = *import_bounds.borrow() {
                            v.shell_popup(
                                PopupKind::Import,
                                gpui_kit::point(bounds.left(), bounds.top() - px(4.)),
                                cx,
                            );
                        }
                    })),
            )
            .child(
                bottom_row("settings", "Sync Settings", Icon::Settings)
                    .mt(px(4.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(color(palette.border))
                    .on_click(cx.listener(|v, _, window, cx| {
                        if v.shell_modal_open() {
                            return;
                        }
                        v.shell_dismiss_popup(cx);
                        v.open_settings(window, cx);
                    })),
            )
            .into_any_element()
    }

    fn shell_note_row(
        &self,
        note: NoteMeta,
        index: usize,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.current.as_ref().is_some_and(|n| n.id == note.id)
            || self.selected.contains(&note.id);
        let title = if note.title.is_empty() {
            "New note".to_string()
        } else {
            note.title.clone()
        };
        let right = note.clone();
        let expiry = note.trashed_at.map(|time| {
            let seconds = (time + chrono::Duration::days(90) - chrono::Utc::now())
                .num_seconds()
                .max(0);
            let days = (seconds + 86399) / 86400;
            if days == 0 {
                "Expires today".into()
            } else {
                format!("Expires in {days} day{}", if days == 1 { "" } else { "s" })
            }
        });
        div()
            .id(SharedString::from(format!("row-{}", note.id)))
            .role(gpui_kit::Role::ListBoxOption)
            .aria_label(title.clone())
            .relative()
            .w_full()
            .px(px(12.))
            .py(px(7.))
            .border_b_1()
            .border_color(color(palette.border))
            .cursor_pointer()
            .bg(color(if selected {
                palette.list_selected
            } else if index % 2 == 0 {
                palette.list_stripe_a
            } else {
                palette.list_stripe_b
            }))
            .when(!selected, |row| {
                row.hover(move |s| s.bg(color(palette.hover)))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .text_size(px(metrics::NOTE_FONT_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.2))
                    .text_color(color(if selected {
                        palette.list_selected_text
                    } else {
                        palette.text
                    }))
                    .when(note.pinned, |title| {
                        title.child(
                            div()
                                .flex_shrink_0()
                                .mr(px(4.))
                                .text_size(px(11.))
                                .child("📌 "),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(title),
                    ),
            )
            .when_some(expiry, |row, expiry: String| {
                row.child(
                    div()
                        .mt(px(2.))
                        .text_size(px(11.))
                        .italic()
                        .line_height(relative(1.2))
                        .text_color(color(if selected {
                            palette.list_selected_text
                        } else {
                            palette.danger
                        }))
                        .child(expiry),
                )
            })
            .when(note.has_conflict || note.sync_failed, |row| {
                row.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.))
                        .bg(color(palette.danger)),
                )
            })
            .when(note.filetype == "sh" || note.filetype == "json", |row| {
                row.child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.))
                        .bg(color(if note.filetype == "sh" {
                            palette.stripe_sh
                        } else {
                            palette.stripe_json
                        })),
                )
            })
            .on_click(cx.listener(move |v, event, window, cx| {
                if v.shell_modal_open() {
                    return;
                }
                v.shell_dismiss_popup(cx);
                v.click_note(note.clone(), event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, event: &gpui_kit::MouseDownEvent, window, cx| {
                    if v.shell_modal_open() {
                        return;
                    }
                    if !v.selected.contains(&right.id) {
                        v.selected.clear();
                        v.anchor = Some(right.id.clone());
                        v.open_note(right.id.clone(), window, cx);
                    }
                    v.shell_popup(PopupKind::Note(right.clone()), event.position, cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    fn shell_search_input(
        &self,
        find: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = if find { &self.find_input } else { &self.search };
        let has_text = !state.read(cx).value().is_empty();
        let focused = gpui_kit::Focusable::focus_handle(state.read(cx), cx).is_focused(window);
        let field = Input::new(state)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .aria_label(if find { "Find in note" } else { "Search notes" })
            .text_size(px(if find { 12. } else { 13. }))
            .line_height(relative(1.2))
            .h(px(if find { 25. } else { 30. }))
            .py(px(0.))
            .pl(px(if find { 26. } else { 30. }))
            .pr(px(26.))
            .text_color(color(palette.text));
        div()
            .id(if find { "find-wrap" } else { "search-wrap" })
            .relative()
            .min_w_0()
            .h(px(if find { 27. } else { 32. }))
            .when(find, |field| field.w(px(160.)))
            .when(!find, |field| field.flex_1())
            .border_1()
            .border_color(color(if focused {
                palette.icon
            } else {
                palette.border
            }))
            .rounded(px(6.))
            .bg(color(palette.search_input_bg))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    if find && !v.shell_modal_open() && !v.find_open {
                        v.find_open = true;
                        cx.notify();
                    }
                }),
            )
            .child(field)
            .child(
                div()
                    .absolute()
                    .left(px(if find { 8. } else { 9. }))
                    .top(px(if find { 7. } else { 8. }))
                    .child(icon(
                        Icon::Search,
                        color(palette.text_muted),
                        if find { 12. } else { 14. },
                    )),
            )
            .when(has_text, |field| {
                field.child(
                    control(
                        if find { "find-clear" } else { "search-clear" },
                        if find { "Clear find" } else { "Clear search" },
                        palette,
                    )
                    .absolute()
                    .right(px(5.))
                    .top(px(if find { 5. } else { 7. }))
                    .px(px(4.))
                    .py(px(2.))
                    .text_size(px(12.))
                    .line_height(relative(1.))
                    .text_color(color(palette.text_muted))
                    .child("✕")
                    .on_click(cx.listener(move |v, _, window, cx| {
                        if v.shell_modal_open() {
                            return;
                        }
                        let input = if find { &v.find_input } else { &v.search };
                        input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                            input.focus(window, cx);
                        });
                        if find {
                            v.editor
                                .update(cx, |editor, cx| editor.set_search_query("", true, cx));
                        } else {
                            v.reload(window, cx);
                        }
                        cx.notify();
                    })),
                )
            })
            .into_any_element()
    }

    fn shell_list(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("list-column")
            .w(px(self.panels.list))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(color(palette.list_bg))
            .child(
                div()
                    .h(px(metrics::HEADER_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(color(palette.border))
                    .child(self.shell_search_input(false, palette, window, cx))
                    .child(
                        control("new-note", "New note", palette)
                            .px(px(8.))
                            .py(px(6.))
                            .child(icon(Icon::NewNote, color(palette.icon), 18.))
                            .on_click(cx.listener(|v, _, window, cx| {
                                if !v.shell_modal_open() {
                                    v.shell_dismiss_popup(cx);
                                    v.new_note(window, cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .id("notes-list")
                    .track_focus(&self.list_focus)
                    .role(gpui_kit::Role::ListBox)
                    .aria_label("Notes")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .on_key_down(
                        cx.listener(|v, event: &gpui_kit::KeyDownEvent, window, cx| {
                            if v.shell_modal_open() || v.popup.is_some() {
                                return;
                            }
                            match event.keystroke.key.as_str() {
                                "down" => {
                                    v.navigate_notes(1, window, cx);
                                    cx.stop_propagation();
                                }
                                "up" => {
                                    v.navigate_notes(-1, window, cx);
                                    cx.stop_propagation();
                                }
                                "enter" => {
                                    v.editor.update(cx, |editor, cx| editor.focus(window, cx));
                                    cx.stop_propagation();
                                }
                                _ => {}
                            }
                        }),
                    )
                    .children(
                        self.visible()
                            .into_iter()
                            .enumerate()
                            .map(|(index, note)| self.shell_note_row(note, index, palette, cx)),
                    ),
            )
            .into_any_element()
    }

    fn shell_tags(&self, palette: Palette, available: f32, cx: &mut Context<Self>) -> AnyElement {
        let readonly = self.readonly() || self.shell_modal_open();
        div()
            .id("tag-entry")
            .key_context("DraftnoteTag")
            .w(px(260.))
            .h(px(28.))
            .min_w_0()
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(10.))
            .border_1()
            .border_color(color(palette.border))
            .rounded(px(6.))
            .bg(color(palette.search_input_bg))
            .when(self.readonly(), |tags| tags.opacity(0.6))
            .child(icon(Icon::Tag, color(palette.text_muted), 14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .overflow_hidden()
                    .when(!self.tags.is_empty(), |row| {
                        row.child(
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .overflow_hidden()
                                .when(available >= 700., |pills| pills.flex_shrink_0())
                                .children(self.tags.iter().cloned().enumerate().map(
                                    |(index, tag)| {
                                        let remove_label = format!("Remove tag {tag}");
                                        div()
                                            .flex()
                                            .items_center()
                                            .flex_shrink_0()
                                            .gap(px(4.))
                                            .pl(px(8.))
                                            .pr(px(4.))
                                            .py(px(1.))
                                            .rounded(px(10.))
                                            .text_size(px(11.))
                                            .line_height(relative(1.4))
                                            .text_color(color(palette.text))
                                            .bg(color(palette.tag_pill_bg))
                                            .when(self.dark, |pill| {
                                                pill.shadow(vec![gpui_kit::BoxShadow {
                                                    inset: true,
                                                    color: color(palette.tag_pill_border),
                                                    offset: gpui_kit::point(px(0.), px(0.)),
                                                    blur_radius: px(0.),
                                                    spread_radius: px(1.),
                                                }])
                                            })
                                            .child(tag.clone())
                                            .when(!self.readonly(), |pill| {
                                                pill.child(
                                                    control(
                                                        ("tag-remove", index),
                                                        remove_label,
                                                        palette,
                                                    )
                                                    .rounded_full()
                                                    .px(px(4.))
                                                    .py(px(1.))
                                                    .text_size(px(11.))
                                                    .line_height(relative(1.))
                                                    .text_color(color(palette.text_muted))
                                                    .child("×")
                                                    .on_click(cx.listener(
                                                        move |v, _, window, cx| {
                                                            if v.readonly() || v.shell_modal_open()
                                                            {
                                                                return;
                                                            }
                                                            v.tags.retain(|value| value != &tag);
                                                            v.changed(window, cx);
                                                        },
                                                    )),
                                                )
                                            })
                                    },
                                )),
                        )
                    })
                    .child(
                        Input::new(&self.tag_input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .readonly(readonly)
                            .aria_label("Add tag")
                            .flex_1()
                            .min_w(px(60.))
                            .h(px(24.))
                            .px(px(0.))
                            .py(px(2.))
                            .text_size(px(12.))
                            .line_height(relative(1.2))
                            .text_color(color(palette.text)),
                    ),
            )
            .on_action(cx.listener(|v, _: &TagTab, window, cx| {
                if v.shell_modal_open() {
                    return;
                }
                if !v.commit_tag(window, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|v, _: &TagBackspace, window, cx| {
                if v.shell_modal_open() {
                    return;
                }
                if !v.readonly() && v.tag_input.read(cx).value().is_empty() && !v.tags.is_empty() {
                    v.tags.pop();
                    v.changed(window, cx);
                } else {
                    cx.propagate();
                }
            }))
            .into_any_element()
    }

    fn shell_toolbar(
        &self,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let matcher = &self.editor.read(cx).search_session().matcher;
        let available = self
            .panels
            .toolbar_width(window.viewport_size().width.as_f32());
        let compact = available < 700.;
        let count = matcher.matched_ranges().len();
        let find_count = if self.find_input.read(cx).value().is_empty() {
            String::new()
        } else {
            format!("{count} found")
        };
        div()
            .id("editor-toolbar")
            .h(px(metrics::HEADER_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(if available < 164. { 0. } else { 4. }))
            .px(px(if available < 164. { 0. } else { 12. }))
            .bg(color(palette.toolbar_bg))
            .border_b_1()
            .border_color(color(palette.border))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(if compact { 0. } else { 4. }))
                    .overflow_hidden()
                    .when(available >= 300., |left| {
                        left.child(
                            control("toggle-nav", "Toggle sidebar", palette)
                                .px(px(8.))
                                .py(px(6.))
                                .text_size(px(16.))
                                .line_height(relative(1.))
                                .child("◨")
                                .on_click(cx.listener(|v, _, _, cx| {
                                    if v.shell_modal_open() {
                                        return;
                                    }
                                    v.panels.visible = !v.panels.visible;
                                    v.resizing = None;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(if compact { 0. } else { 4. }))
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .min_w_0()
                                    .max_w(relative(1.))
                                    .flex_shrink_0()
                                    .when(compact, |find| {
                                        find.w(px(if available < 440. { 160. } else { 200. }))
                                    })
                                    .gap(px(if compact { 0. } else { 8. }))
                                    .ml(px(if compact { 0. } else { 8. }))
                                    .child(self.shell_search_input(true, palette, window, cx))
                                    .when(available >= 440., |find| {
                                        find.child(
                                            div()
                                                .min_w(px(40.))
                                                .flex_shrink_0()
                                                .text_size(px(11.))
                                                .text_color(color(palette.text_muted))
                                                .child(find_count),
                                        )
                                    }),
                            )
                            .child(div().flex_1().min_w_0())
                            .child(self.shell_tags(palette, available, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .flex_shrink_0()
                    .child(
                        control("font-down", "Smaller text", palette)
                            .px(px(8.))
                            .py(px(6.))
                            .text_size(px(13.))
                            .line_height(relative(1.))
                            .child("A−")
                            .on_click(cx.listener(|v, _, _, cx| {
                                if !v.shell_modal_open() {
                                    v.adjust_font(-1., cx);
                                }
                            })),
                    )
                    .child(
                        control("font-up", "Larger text", palette)
                            .px(px(8.))
                            .py(px(6.))
                            .text_size(px(16.))
                            .line_height(relative(1.))
                            .child("A+")
                            .on_click(cx.listener(|v, _, _, cx| {
                                if !v.shell_modal_open() {
                                    v.adjust_font(1., cx);
                                }
                            })),
                    )
                    .child(
                        control(
                            "preview",
                            if self.preview_open {
                                "Edit note"
                            } else {
                                "Preview markdown"
                            },
                            palette,
                        )
                        .px(px(8.))
                        .py(px(6.))
                        .when(self.preview_open, |button| {
                            button.bg(color(palette.nav_icon_accent))
                        })
                        .child(icon(
                            Icon::Preview,
                            color(if self.preview_open {
                                Color::rgb(0xffffff)
                            } else {
                                palette.icon
                            }),
                            16.,
                        ))
                        .on_click(cx.listener(|v, _, window, cx| {
                            if !v.shell_modal_open() {
                                v.toggle_preview(window, cx);
                            }
                        })),
                    )
                    .child(
                        control("theme", "Toggle theme", palette)
                            .px(px(8.))
                            .py(px(6.))
                            .text_size(px(16.))
                            .line_height(relative(1.))
                            .child("◐")
                            .on_click(cx.listener(|v, _, window, cx| {
                                if !v.shell_modal_open() {
                                    v.toggle_theme(window, cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    fn shell_editor(
        &self,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editor = self.editor.read(cx);
        let ranges = editor.search_session().matcher.matched_ranges();
        let ruler = div()
            .id("find-scrollbar")
            .relative()
            .w(px(12.))
            .h_full()
            .flex_shrink_0()
            .bg(color(palette.find_track))
            .border_l_1()
            .border_color(color(palette.border))
            .children(ranges.iter().cloned().enumerate().map(|(index, range)| {
                div()
                    .id(("match", index))
                    .role(gpui_kit::Role::Button)
                    .aria_label(format!("Find match {}", index + 1))
                    .absolute()
                    .top(relative(
                        editor
                            .overview_ratio_for_offset(range.start)
                            .map(|ratio| {
                                let height = editor.scrollable_content_height().unwrap_or(px(1.));
                                (ratio - px(4.) / height.max(px(1.))).clamp(0., 1.)
                            })
                            .unwrap_or(0.),
                    ))
                    .right(px(1.))
                    .w(px(8.))
                    .h(px(3.))
                    .rounded(px(1.))
                    .bg(color(palette.find_tick))
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, _, window, cx| {
                        if v.shell_modal_open() {
                            return;
                        }
                        v.editor.update(cx, |editor, cx| {
                            editor.set_selected_range(range.clone(), cx);
                            editor.focus(window, cx);
                        });
                    }))
            }));
        div()
            .id("editor-area")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .overflow_hidden()
            .bg(color(palette.editor_bg))
            .child(if self.preview_open {
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(px(8.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        self.render_preview(px(self
                            .panels
                            .preview_content_width(window.viewport_size().width.as_f32()))),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        Editor::new(&self.editor)
                            .with_size(gpui_kit::component::Size::XSmall)
                            .readonly(self.readonly() || self.shell_modal_open())
                            .when(self.readonly(), |editor| editor.opacity(0.85))
                            .appearance(false)
                            .bordered(false)
                            .aria_label(if self.readonly() {
                                "Note editor, read-only"
                            } else {
                                "Note editor"
                            })
                            .font_family(fonts::UI)
                            .text_size(px(self.font_size))
                            .line_height(relative(metrics::EDITOR_LINE_HEIGHT))
                            .size_full(),
                    )
                    .into_any_element()
            })
            .child(ruler)
            .into_any_element()
    }

    fn shell_splitter(&self, panel: Panel, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let (id, label) = match panel {
            Panel::Navigation => ("navigation-divider", "Navigation divider"),
            Panel::List => ("list-divider", "Note list divider"),
        };
        div()
            .id(id)
            .role(gpui_kit::Role::Splitter)
            .aria_label(label)
            .w(px(4.))
            .h_full()
            .flex_shrink_0()
            .bg(color(palette.border))
            .hover(move |style| style.bg(color(palette.icon)))
            .cursor(gpui_kit::CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &gpui_kit::MouseDownEvent, _, cx| {
                    if v.shell_modal_open() {
                        return;
                    }
                    let width = match panel {
                        Panel::Navigation => v.panels.navigation,
                        Panel::List => v.panels.list,
                    };
                    v.resizing = Some((panel, event.position.x, width));
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    fn shell_popup_items(&self, popup: &PopupState) -> Vec<PopupItem> {
        let mut items = Vec::new();
        let mut add = |label: String, command, danger| {
            items.push(PopupItem {
                label,
                command,
                danger,
            })
        };
        match &popup.kind {
            PopupKind::Import => {
                add("From Directory…".into(), Command::Import(true), false);
                add("From Files…".into(), Command::Import(false), false);
            }
            PopupKind::Export(view) => {
                add(
                    "Export as Markdown".into(),
                    Command::Export(view.clone(), "md"),
                    false,
                );
                add(
                    "Export as Text".into(),
                    Command::Export(view.clone(), "txt"),
                    false,
                );
            }
            PopupKind::Note(note) => {
                let batch = self.selected.len() > 1 && self.selected.contains(&note.id);
                let count = self.selected.len();
                let command = |action| Command::Note(note.id.clone(), action);
                if !batch {
                    add(
                        if note.pinned { "Unpin" } else { "Pin to Top" }.into(),
                        command("pin"),
                        false,
                    );
                    add("Duplicate Note".into(), command("duplicate"), false);
                    add("History…".into(), command("history"), false);
                    if note.filetype != "sh" {
                        add("Mark as Shell".into(), command("sh"), false);
                    }
                    if note.filetype != "json" {
                        add("Mark as JSON".into(), command("json"), false);
                    }
                    if !note.filetype.is_empty() && note.filetype != "md" {
                        add("Mark as Markdown".into(), command("md"), false);
                    }
                }
                if note.trashed {
                    add(
                        if batch {
                            format!("Restore {count}")
                        } else {
                            "Restore from Trash".into()
                        },
                        command("restore"),
                        false,
                    );
                    add(
                        if batch {
                            format!("Delete {count} Permanently")
                        } else {
                            "Delete Permanently".into()
                        },
                        command("delete"),
                        true,
                    );
                } else {
                    add(
                        if batch {
                            format!("Move {count} to Trash")
                        } else {
                            "Move to Trash".into()
                        },
                        command("trash"),
                        true,
                    );
                }
            }
        }
        items
    }

    fn shell_render_popup(
        &self,
        popup: PopupState,
        palette: Palette,
        viewport_height: gpui_kit::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let items = self.shell_popup_items(&popup);

        let above_anchor = matches!(popup.kind, PopupKind::Import);
        div()
            .id("shell-popup")
            .role(gpui_kit::Role::Menu)
            .aria_label(match popup.kind {
                PopupKind::Import => "Import Notes",
                PopupKind::Export(_) => "Export notes",
                PopupKind::Note(_) => "Note actions",
            })
            .absolute()
            .left(popup.position.x)
            .when(above_anchor, |menu| {
                menu.bottom(viewport_height - popup.position.y)
            })
            .when(!above_anchor, |menu| menu.top(popup.position.y))
            .min_w(px(180.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(color(palette.menu_bg))
            .border_1()
            .border_color(color(palette.menu_border))
            .shadow(vec![gpui_kit::BoxShadow {
                inset: false,
                color: color(Color::rgba(0x000000, 0.35)),
                offset: gpui_kit::point(px(0.), px(6.)),
                blur_radius: px(10.),
                spread_radius: px(0.),
            }])
            .on_mouse_down_out(
                cx.listener(|v, _: &gpui_kit::MouseDownEvent, _, cx| v.shell_dismiss_popup(cx)),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .children(items.into_iter().enumerate().map(|(index, item)| {
                div()
                    .id(("popup-item", index))
                    .role(gpui_kit::Role::MenuItem)
                    .aria_label(item.label.clone())
                    .px(px(14.))
                    .py(px(7.))
                    .text_size(px(13.))
                    .line_height(relative(1.2))
                    .text_color(color(if item.danger {
                        palette.danger
                    } else {
                        palette.menu_fg
                    }))
                    .cursor_pointer()
                    .hover(move |style| style.bg(color(palette.menu_hover)))
                    .child(item.label)
                    .on_click(cx.listener(move |v, _, window, cx| {
                        v.shell_dismiss_popup(cx);
                        if v.shell_modal_open() {
                            return;
                        }
                        match &item.command {
                            Command::Import(directory) => v.choose_import(*directory, window, cx),
                            Command::Export(view, format) => {
                                v.choose_export_for(view.clone(), format, window, cx)
                            }
                            Command::Note(id, action) => {
                                v.action_on(id.clone(), action, window, cx)
                            }
                        }
                        cx.stop_propagation();
                    }))
            }))
            .into_any_element()
    }

    pub(super) fn shell_actions(
        root: gpui_kit::Stateful<gpui_kit::Div>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        root.on_action(cx.listener(|_, _: &menus::Zoom, window, cx| {
            window.zoom_window();
            cx.stop_propagation();
        }))
        .on_action(cx.listener(|_, _: &menus::Minimize, window, cx| {
            window.minimize_window();
            cx.stop_propagation();
        }))
        .on_action(cx.listener(|_, _: &menus::Fullscreen, window, cx| {
            window.toggle_fullscreen();
            cx.stop_propagation();
        }))
        .on_action(cx.listener(
            |v, _: &menus::CloseWindow, window, cx| match v.finish_editing(cx) {
                Ok(()) => window.remove_window(),
                Err(error) => eprintln!("Close Window cancelled: {error}"),
            },
        ))
        .on_action(cx.listener(|v, _: &NewNote, window, cx| {
            if !v.shell_modal_open() {
                v.new_note(window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &Find, window, cx| {
            if !v.shell_modal_open() {
                v.show_find(window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &ImportFiles, window, cx| {
            if !v.shell_modal_open() {
                v.choose_import(false, window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &ImportFolder, window, cx| {
            if !v.shell_modal_open() {
                v.choose_import(true, window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &ExportMarkdown, window, cx| {
            if !v.shell_modal_open() {
                v.choose_export_for(v.view.clone(), "md", window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &ExportText, window, cx| {
            if !v.shell_modal_open() {
                v.choose_export_for(v.view.clone(), "txt", window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &ToggleTheme, window, cx| {
            if !v.shell_modal_open() {
                v.toggle_theme(window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &FontUp, _, cx| {
            if !v.shell_modal_open() {
                v.adjust_font(1., cx);
            }
        }))
        .on_action(cx.listener(|v, _: &FontDown, _, cx| {
            if !v.shell_modal_open() {
                v.adjust_font(-1., cx);
            }
        }))
        .on_action(cx.listener(|v, _: &TogglePreview, window, cx| {
            if !v.shell_modal_open() {
                v.toggle_preview(window, cx);
            }
        }))
        .on_action(cx.listener(|v, _: &ToggleNavigation, _, cx| {
            if !v.shell_modal_open() {
                v.panels.visible = !v.panels.visible;
                v.resizing = None;
                cx.notify();
            }
        }))
    }

    pub(super) fn render_shell(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = Palette::for_dark(self.dark);
        let nav = self.shell_navigation(palette, window, cx);
        let list = self.shell_list(palette, window, cx);
        let toolbar = self.shell_toolbar(palette, window, cx);
        let editor = self.shell_editor(palette, window, cx);
        let nav_splitter = self.shell_splitter(Panel::Navigation, palette, cx);
        let list_splitter = self.shell_splitter(Panel::List, palette, cx);
        let popup = if self.shell_modal_open() {
            None
        } else {
            self.popup.clone()
        };
        let viewport_height = window.viewport_size().height;
        div()
            .id("workspace")
            .key_context(if popup.is_some() {
                "DraftnotePopup"
            } else {
                "DraftnoteWorkspace"
            })
            .relative()
            .size_full()
            .flex()
            .font_family(fonts::UI)
            .text_size(px(metrics::UI_FONT_SIZE))
            .line_height(relative(1.2))
            .bg(color(palette.bg))
            .text_color(color(palette.text))
            .capture_key_down(cx.listener(|v, event: &gpui_kit::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && v.popup.is_some() && !v.shell_modal_open() {
                    v.shell_dismiss_popup(cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|v, _: &DismissShellPopup, _, cx| {
                if v.popup.is_some() && !v.shell_modal_open() {
                    v.shell_dismiss_popup(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_mouse_move(cx.listener(|v, event: &gpui_kit::MouseMoveEvent, _, cx| {
                if v.shell_modal_open() {
                    return;
                }
                if let Some((panel, start, width)) = v.resizing {
                    v.panels
                        .resize(panel, width, (event.position.x - start).as_f32());
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _: &gpui_kit::MouseUpEvent, _, _| {
                    v.resizing = None;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|v, _: &gpui_kit::MouseUpEvent, _, _| {
                    v.resizing = None;
                }),
            )
            .when(cfg!(target_os = "macos"), |root| {
                Self::shell_actions(root, cx)
            })
            .when(self.panels.visible, |root| {
                root.child(nav).child(nav_splitter)
            })
            .child(list)
            .child(list_splitter)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(toolbar)
                    .child(editor),
            )
            .when_some(popup, |root, popup| {
                root.child(self.shell_render_popup(popup, palette, viewport_height, cx))
            })
            .when(self.settings.is_some(), |root| {
                root.child(self.render_settings(cx))
            })
            .when(self.history.is_some(), |root| {
                root.child(self.render_history(cx))
            })
            .when_some(self.error.clone(), |root, error| {
                root.child(
                    div()
                        .id("sync-error-msg")
                        .role(gpui_kit::Role::Alert)
                        .absolute()
                        .bottom(px(16.))
                        .right(px(16.))
                        .max_w(px(420.))
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(6.))
                        .bg(color(palette.nav_bg))
                        .border_1()
                        .border_color(color(palette.border))
                        .text_color(color(palette.text))
                        .child(error),
                )
            })
            .into_any_element()
    }
}
