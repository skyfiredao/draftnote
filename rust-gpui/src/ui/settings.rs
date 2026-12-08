use super::style::color;
use super::*;
use crate::appearance::{Color, Palette};
use crate::controller::Configure;
use gpui_kit::base::{Button as BaseButton, Checkbox, CheckboxState};
use gpui_kit::component::input::InputContentType;
use gpui_kit::{BoxShadow, Focusable, FontWeight, point};

fn interval_arrow(increase: bool, dark: bool) -> gpui_kit::AnyElement {
    gpui_kit::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut path = gpui_kit::PathBuilder::stroke(px(1.5));
            let (edge, center) = if increase { (5.5, 2.5) } else { (2.5, 5.5) };
            path.move_to(bounds.origin + point(px(3.), px(edge)));
            path.line_to(bounds.origin + point(px(6.5), px(center)));
            path.line_to(bounds.origin + point(px(10.), px(edge)));
            match path.build() {
                Ok(path) => window.paint_path(
                    path,
                    color(Color::rgb(if dark { 0x242424 } else { 0x7d7d7d })),
                ),
                Err(error) => eprintln!("Interval control: {error}"),
            }
        },
    )
    .size_full()
    .into_any_element()
}

fn api_checkmark() -> gpui_kit::AnyElement {
    gpui_kit::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut path = gpui_kit::PathBuilder::stroke(px(1.5));
            path.move_to(bounds.origin + point(px(3.), px(6.5)));
            path.line_to(bounds.origin + point(px(5.2), px(8.7)));
            path.line_to(bounds.origin + point(px(8.8), px(3.6)));
            match path.build() {
                Ok(path) => window.paint_path(path, color(Color::rgb(0x252525))),
                Err(error) => eprintln!("API mode control: {error}"),
            }
        },
    )
    .size_full()
    .into_any_element()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Loading,
    Editing,
    Validating,
    Validated,
}

pub(super) struct SettingsForm {
    repo: Entity<InputState>,
    server: Entity<InputState>,
    username: Entity<InputState>,
    token: Entity<InputState>,
    pin: Entity<InputState>,
    interval: Entity<InputState>,
    use_api: bool,
    keep_token: bool,
    pub(super) stage: Stage,
    validated: Option<Vec<String>>,
    message: String,
    lock_until: i64,
    focus: FocusHandle,
    action_focus: FocusHandle,
    task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsForm {
    fn fingerprint(&self, cx: &gpui_kit::App) -> Vec<String> {
        vec![
            self.repo.read(cx).value().trim().into(),
            self.server.read(cx).value().trim().into(),
            self.username.read(cx).value().trim().into(),
            if self.keep_token {
                "KEEP_TOKEN".into()
            } else {
                self.token.read(cx).value().to_string()
            },
            self.pin.read(cx).value().to_string(),
            self.interval.read(cx).value().to_string(),
            self.use_api.to_string(),
        ]
    }
    fn input(&self, cx: &gpui_kit::App) -> Configure {
        Configure {
            repo_url: self.repo.read(cx).value().trim().into(),
            server_url: self.server.read(cx).value().trim().into(),
            username: self.username.read(cx).value().trim().into(),
            token: if self.keep_token {
                String::new()
            } else {
                self.token.read(cx).value().trim().into()
            },
            encryption_pin: self.pin.read(cx).value().to_string(),
            sync_interval_seconds: self.interval.read(cx).value().parse().unwrap_or(10),
            keep_token: self.keep_token,
            use_api: self.use_api,
        }
    }
}

impl NotesWindow {
    fn step_settings_interval(&mut self, step: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.settings.as_mut() else {
            return;
        };
        if form.stage != Stage::Editing {
            return;
        }
        let value = form.interval.read(cx).value().parse::<i64>().unwrap_or(10);
        form.interval.update(cx, |input, cx| {
            input.set_value(value.saturating_add(step).max(1).to_string(), window, cx);
        });
        form.validated = None;
        cx.notify();
    }

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            return;
        }
        self.commit_tag(window, cx);
        if self.flush_current(cx).is_err() {
            return;
        }
        let cfg = self.backend.get_config();
        let repo = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://github.com/user/repo")
                .default_value(cfg.repo_url)
        });
        let server = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("optional; overrides repo host")
                .default_value(cfg.server_url)
        });
        let username = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("username")
                .default_value(cfg.username)
        });
        let token = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("access token")
                .default_value(if cfg.has_token {
                    "••••••••"
                } else {
                    ""
                })
        });
        let pin = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("6 digits to encrypt; blank for plaintext")
                .default_value(if cfg.encryption_enabled || cfg.encryption_transition {
                    "••••••"
                } else {
                    ""
                })
        });
        let interval = cx.new(|cx| {
            InputState::new(window, cx).default_value(cfg.sync_interval_seconds.max(1).to_string())
        });
        let mut subscriptions = Vec::new();
        for (is_token, field) in [
            (false, &repo),
            (false, &server),
            (false, &username),
            (true, &token),
            (false, &pin),
            (false, &interval),
        ] {
            field.update(cx, |field, cx| {
                field.set_placeholder_foreground(color(Color::rgb(0xa9a9a9)), cx);
            });
            subscriptions.push(
                cx.subscribe_in(field, window, move |view, _, event, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        if let Some(form) = view.settings.as_mut() {
                            if is_token {
                                form.keep_token = false;
                            }
                            form.validated = None;
                            if form.stage == Stage::Validated {
                                form.stage = Stage::Editing;
                            }
                        }
                        cx.notify();
                    }
                }),
            );
        }
        self.settings = Some(SettingsForm {
            repo,
            server,
            username,
            token,
            pin,
            interval,
            use_api: cfg.use_api,
            keep_token: cfg.has_token,
            stage: Stage::Loading,
            validated: None,
            message: "Loading settings…".into(),
            lock_until: cfg.encryption_locked_until,
            focus: cx.focus_handle().tab_stop(false),
            action_focus: cx.focus_handle(),
            task: None,
            _subscriptions: subscriptions,
        });
        if let Some(form) = &self.settings {
            window.focus(&form.focus, cx);
        }
        let backend = self.backend.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    backend
                        .runtime()
                        .block_on(backend.begin_settings_validation())
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, _, cx| {
                if let Some(form) = v.settings.as_mut() {
                    form.stage = Stage::Editing;
                    form.message = match result {
                        Ok(()) => String::new(),
                        Err(error) => error,
                    };
                }
                cx.notify();
            }) {
                eprintln!("Settings window: {error}");
            }
        });
        if let Some(form) = self.settings.as_mut() {
            form.task = Some(task);
        }
        cx.notify();
    }

    pub(super) fn validate_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.settings.as_mut() else {
            return;
        };
        if form.stage != Stage::Editing {
            return;
        }
        let input = form.input(cx);
        let saved_pin = self.backend.get_config().encryption_enabled
            || self.backend.get_config().encryption_transition;
        if !(crate::config::valid_encryption_pin(&input.encryption_pin)
            || (input.encryption_pin == "••••••" && saved_pin))
        {
            form.message = "PIN must be empty or exactly 6 digits".into();
            cx.notify();
            return;
        }
        let fingerprint = form.fingerprint(cx);
        form.stage = Stage::Validating;
        form.validated = None;
        form.message = "Validating…".into();
        window.focus(&form.focus, cx);
        let backend = self.backend.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let (result, cfg) = cx
                .background_executor()
                .spawn(async move {
                    let result = backend.runtime().block_on(async {
                        backend.settings_closed();
                        backend.configure(input).await?;
                        backend.validate_sync().await
                    });
                    if result.is_err() {
                        if let Err(error) = backend
                            .runtime()
                            .block_on(backend.begin_settings_validation())
                        {
                            eprintln!("Settings gate: {error}");
                        }
                    }
                    (result, backend.get_config())
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, window, cx| {
                if let Some(form) = v.settings.as_mut() {
                    form.lock_until = cfg.encryption_locked_until;
                    match result {
                        Ok(message) if form.fingerprint(cx) == fingerprint => {
                            form.stage = Stage::Validated;
                            form.validated = Some(fingerprint);
                            form.message = message;
                        }
                        Ok(_) => {
                            form.stage = Stage::Editing;
                            form.message =
                                "Settings changed during validation; validate again".into();
                        }
                        Err(error) => {
                            form.stage = Stage::Editing;
                            form.message = error;
                        }
                    }
                    window.focus(
                        if form.stage == Stage::Validated {
                            &form.action_focus
                        } else {
                            &form.focus
                        },
                        cx,
                    );
                }
                cx.notify();
            }) {
                eprintln!("Settings validation window: {error}");
            }
        });
        if let Some(form) = self.settings.as_mut() {
            form.task = Some(task);
        }
        cx.notify();
    }

    pub(super) fn close_settings(
        &mut self,
        saved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = &self.settings else {
            return;
        };
        let allowed = if saved {
            form.stage == Stage::Validated && form.validated.as_ref() == Some(&form.fingerprint(cx))
        } else {
            form.stage == Stage::Editing
        };
        if !allowed {
            return;
        }
        self.backend.settings_closed();
        self.settings = None;
        self.poll(window, cx);

        self.refresh_current(window, cx);
        self.reload(window, cx);
        self.editor
            .update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let Some(form) = &self.settings else {
            return div().into_any_element();
        };
        let disabled = form.stage != Stage::Editing;
        let p = Palette::for_dark(self.dark);

        let field = |state: &Entity<InputState>, label: &'static str, secret, bottom| {
            let input = Input::new(state)
                .aria_label(label)
                .appearance(true)
                .bordered(true)
                .focus_bordered(true)
                .disabled(disabled)
                .w_full()
                .min_h(px(32.))
                .max_h(px(32.))
                .px(px(10.))
                .py(px(7.))
                .text_size(px(13.))
                .line_height(px(16.))
                .bg(color(p.search_input_bg))
                .border_1()
                .border_color(color(p.border))
                .rounded(px(6.));
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .mb(px(bottom))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(14.))
                        .text_color(color(p.text_muted))
                        .mb(px(4.))
                        .child(label),
                )
                .child(if secret {
                    input.content_type(InputContentType::Password)
                } else {
                    input
                })
        };
        let button = |id, label: &'static str, primary| {
            BaseButton::new(id)
                .accessibility_label(label)
                .child(label)
                .flex_shrink_0()
                .px(px(14.))
                .py(px(7.))
                .text_size(px(13.))
                .line_height(px(16.))
                .border_1()
                .rounded(px(6.))
                .border_color(color(if primary {
                    Color::rgba(0, 0.)
                } else {
                    p.border
                }))
                .bg(color(if primary {
                    p.sel_bg
                } else {
                    Color::rgba(0, 0.)
                }))
                .text_color(color(if primary { p.sel_text } else { p.text }))
                .cursor_pointer()
                .hover(move |style| style.bg(color(if primary { p.sel_bg } else { p.hover })))
        };
        let buttons = div()
            .flex()
            .flex_shrink_0()
            .justify_end()
            .gap(px(8.))
            .mt(px(16.))
            .when(form.stage == Stage::Editing, |row| {
                row.child(
                    button("validate-settings", "Validate", false)
                        .mr_auto()
                        .on_click(cx.listener(|v, _, w, cx| v.validate_settings(w, cx))),
                )
                .child(
                    button("cancel-settings", "Cancel", false)
                        .track_focus(&form.action_focus)
                        .on_click(cx.listener(|v, _, w, cx| v.close_settings(false, w, cx))),
                )
            })
            .when(form.stage == Stage::Validated, |row| {
                let disabled = form.validated.as_ref() != Some(&form.fingerprint(cx));
                row.child(
                    button("save-settings", "Save", true)
                        .track_focus(&form.action_focus)
                        .disabled(disabled)
                        .when(disabled, |button| button.opacity(0.45))
                        .on_click(cx.listener(|v, _, w, cx| v.close_settings(true, w, cx))),
                )
            });
        let interval = field(&form.interval, "Sync interval (seconds)", false, 13.)
            .relative()
            .child(
                div()
                    .absolute()
                    .right(px(11.))
                    .top(px(26.))
                    .w(px(13.))
                    .h(px(16.))
                    .flex()
                    .flex_col()
                    .rounded(px(3.))
                    .bg(color(Color::rgb(if self.dark {
                        0x474747
                    } else {
                        0xf3f3f3
                    })))
                    .children(
                        [
                            (1, "Increase sync interval"),
                            (-1, "Decrease sync interval"),
                        ]
                        .into_iter()
                        .map(|(step, label)| {
                            BaseButton::new(label)
                                .accessibility_label(label)
                                .focusable(false)
                                .tab_stop(false)
                                .disabled(disabled)
                                .w_full()
                                .h(px(8.))
                                .child(interval_arrow(step > 0, self.dark))
                                .on_click(cx.listener(move |v, _, window, cx| {
                                    v.step_settings_interval(step, window, cx)
                                }))
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(2.))
                            .right(px(2.))
                            .top(px(7.))
                            .h(px(2.))
                            .bg(color(Color::rgb(if self.dark {
                                0x434343
                            } else {
                                0xe7e7e7
                            }))),
                    ),
            )
            .on_key_down(
                cx.listener(|v, event: &gpui_kit::KeyDownEvent, window, cx| {
                    let step = match event.keystroke.key.as_str() {
                        "up" => 1,
                        "down" => -1,
                        _ => return,
                    };
                    v.step_settings_interval(step, window, cx);
                    cx.stop_propagation();
                }),
            );
        let view = cx.entity().downgrade();
        let checkbox = Checkbox::new("api-mode")
            .accessibility_label("API mode")
            .checked(form.use_api)
            .disabled(disabled)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(15.))
            .mb(px(13.))
            .flex_shrink_0()
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(color(p.text_muted))
            .cursor_pointer()
            .child(
                div()
                    .size(px(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(color(Color::rgb(0xf3f3f3)))
                    .when(form.use_api, |indicator| indicator.child(api_checkmark())),
            )
            .child("API mode")
            .on_change(move |state, _, _, cx| {
                if let Err(error) = view.update(cx, |v, cx| {
                    if let Some(form) = v.settings.as_mut() {
                        if form.stage == Stage::Editing {
                            form.use_api = state == CheckboxState::Checked;
                            form.validated = None;
                            cx.notify();
                        }
                    }
                }) {
                    eprintln!("Settings checkbox: {error}");
                }
            });
        let message = |text: String, ok: bool, error: bool| {
            div()
                .mt(px(12.))
                .px(px(10.))
                .py(px(8.))
                .border_1()
                .rounded(px(6.))
                .text_size(px(12.))
                .line_height(px(16.8))
                .border_color(color(if ok {
                    Color::rgb(if self.dark { 0x2e7d32 } else { 0xa5d6a7 })
                } else if error {
                    p.danger
                } else {
                    p.border
                }))
                .bg(color(if ok {
                    Color::rgb(if self.dark { 0x223b26 } else { 0xe8f5e9 })
                } else if error {
                    Color::rgba(0, 0.)
                } else {
                    p.search_input_bg
                }))
                .text_color(color(if ok {
                    Color::rgb(if self.dark { 0xa5d6a7 } else { 0x2e7d32 })
                } else if error {
                    p.danger
                } else {
                    p.text
                }))
                .child(text)
        };
        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(color(Color::rgba(0, 0.45)))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, w, cx| {
                    v.close_settings(false, w, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child({
                let card = div()
                    .id("settings-card")
                    .track_focus(&form.focus)
                    .capture_key_down(cx.listener(
                        |v, event: &gpui_kit::KeyDownEvent, window, cx| {
                            if event.keystroke.key != "tab" {
                                return;
                            }
                            let Some(form) = &v.settings else {
                                return;
                            };
                            cx.stop_propagation();
                            if form.stage == Stage::Loading || form.stage == Stage::Validating {
                                window.focus(&form.focus, cx);
                                return;
                            }
                            if event.keystroke.modifiers.shift {
                                window.focus_prev(cx);
                            } else {
                                window.focus_next(cx);
                            }
                            if !form.focus.contains_focused(window, cx) {
                                let focus = if event.keystroke.modifiers.shift
                                    || form.stage == Stage::Validated
                                {
                                    form.action_focus.clone()
                                } else {
                                    form.repo.read(cx).focus_handle(cx)
                                };
                                window.focus(&focus, cx);
                            }
                        },
                    ))
                    .w(px(420.))
                    .max_w(gpui_kit::relative(0.92))
                    .py(px(24.))
                    .px(px(28.))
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
                            .text_size(px(16.))
                            .line_height(px(19.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .mb(px(16.))
                            .child("Sync Settings"),
                    )
                    .child(field(&form.repo, "Repo URL", false, 13.))
                    .child(field(&form.server, "Server URL", false, 13.))
                    .child(field(&form.username, "Username", false, 13.))
                    .child(field(&form.token, "Token", true, 12.))
                    .child(checkbox)
                    .child(interval)
                    .child(field(&form.pin, "Encryption PIN", true, 0.))
                    .when(form.lock_until > chrono::Utc::now().timestamp(), |panel| {
                        panel.child(message(
                            format!(
                                "PIN verification locked for {} seconds",
                                form.lock_until - chrono::Utc::now().timestamp()
                            ),
                            false,
                            false,
                        ))
                    })
                    .when(!form.message.is_empty(), |panel| {
                        panel.child(message(
                            form.message.clone(),
                            form.stage == Stage::Validated,
                            form.stage == Stage::Editing,
                        ))
                    })
                    .child(buttons);

                super::geometry::centered_modal(card)
            })
            .into_any_element()
    }
}
