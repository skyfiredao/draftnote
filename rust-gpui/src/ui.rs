use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::text::{MarkdownNode, TextView, markdown_ast};
use gpui_kit::component::input::{
    Editor, EditorState, Input, InputEvent, InputState, TextDecoration, TextDecorationCollection,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AppContext, Bounds, ClickEvent, Context, Entity, FocusHandle, KeyBinding, MouseButton,
    QuitMode, Subscription, Task, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px,
    size,
};

use crate::controller::Backend;
use crate::core::note::{self, Note, NoteMeta};
use crate::layout::{Panel, PanelLayout};
use crate::paths::DataRoot;
use crate::preferences::Preferences;

mod settings;
use settings::SettingsForm;
pub mod geometry;
mod history;
use history::HistoryForm;
mod files;
mod fonts;
mod http;
mod icons;
mod lettering;
pub mod menus;
mod preview_style;
mod shell;
mod shell_syntax;
mod style;

gpui_kit::actions!(
    draftnote,
    [
        Quit,
        NewNote,
        Find,
        TogglePreview,
        ToggleTheme,
        FontUp,
        FontDown,
        ToggleNavigation,
        ImportFiles,
        ImportFolder,
        ExportMarkdown,
        ExportText,
        TagTab,
        TagBackspace,
        CloseHistory
    ]
);

type DiagramImages = Arc<HashMap<String, Result<Arc<gpui_kit::Image>, String>>>;

struct PreviewDocument {
    source: String,
    diagrams: DiagramImages,
}

pub fn run(root: DataRoot) -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let backend =
        Backend::new(Arc::new(root), runtime.handle().clone()).map_err(std::io::Error::other)?;
    let notes = backend.startup_notes().map_err(std::io::Error::other)?;
    let errors = Rc::new(RefCell::new(None));
    let error_slot = errors.clone();
    let application_backend = backend.clone();
    let image_client = http::ImageHttpClient::new(runtime.handle().clone())?;
    gpui_kit::application()
        .with_http_client(image_client)
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            gpui_kit::init(cx);
            #[cfg(target_os = "windows")]
            cx.set_app_identity("com.draftnote.gpui", "draftnote");
            if let Err(error) = style::apply_theme(true, None, cx) {
                *error_slot.borrow_mut() = Some(error);
                cx.quit();
                return;
            }
            menus::install(cx);
            let window_size = size(px(1024.), px(720.));

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    window_size,
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("DraftNote".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            match gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| NotesWindow::new(application_backend, notes, window, cx))
            }) {
                Ok((window, view)) => {
                    let _ = window;
                    let weak = view.downgrade();
                    cx.on_action(move |_: &Quit, cx| {
                        match weak.update(cx, |v, cx| v.finish_editing(cx)) {
                            Ok(Ok(())) => cx.quit(),
                            Ok(Err(error)) => eprintln!("Quit cancelled: {error}"),
                            Err(error) => {
                                eprintln!("Quit: {error}");
                                cx.quit();
                            }
                        }
                    });
                    cx.activate(true);
                }
                Err(error) => {
                    *error_slot.borrow_mut() = Some(error.to_string());
                    cx.quit();
                }
            }
        });
    backend.close();
    runtime.shutdown_timeout(Duration::from_secs(2));
    if let Some(error) = errors.borrow_mut().take() {
        return Err(std::io::Error::other(error).into());
    }
    Ok(())
}

pub(super) struct NotesWindow {
    #[cfg(target_os = "windows")]
    menu_bar: Entity<gpui_kit::component::menu::AppMenuBar>,
    backend: Backend,
    notes: Vec<NoteMeta>,
    current: Option<Note>,
    editor: Entity<EditorState>,
    search: Entity<InputState>,
    tag_input: Entity<InputState>,
    find_input: Entity<InputState>,
    editor_subscription: Option<Subscription>,
    editor_marks: Option<TextDecorationCollection>,
    editor_filetype: String,
    subscriptions: Vec<Subscription>,
    view: String,
    tags: Vec<String>,

    tag_baseline: Vec<String>,
    body_baseline: String,
    selected: HashSet<String>,
    anchor: Option<String>,
    list_focus: FocusHandle,
    nav_focus: FocusHandle,
    dirty: bool,
    revision: u64,
    loading: bool,
    load_invalidated: bool,
    load_epoch: u64,
    save_task: Option<Task<()>>,
    push_task: Option<Task<()>>,
    load_task: Option<Task<()>>,
    reload_task: Option<Task<()>>,
    poll_task: Option<Task<()>>,
    error: Option<String>,
    status: String,
    font_size: f32,
    dark: bool,
    find_open: bool,
    context_open: bool,
    popup: Option<shell::PopupState>,
    preview_open: bool,
    preview_document: Option<PreviewDocument>,
    preview_task: Option<Task<()>>,
    preview_control: Option<merman::OperationControl>,
    preview_epoch: u64,
    settings: Option<SettingsForm>,
    history: Option<HistoryForm>,
    file_busy: bool,
    file_task: Option<Task<()>>,
    panels: PanelLayout,
    resizing: Option<(Panel, gpui_kit::Pixels, f32)>,
}

impl NotesWindow {
    fn new(
        backend: Backend,
        notes: Vec<NoteMeta>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.bind_keys([
            KeyBinding::new("escape", CloseHistory, Some("DraftnoteHistory")),
            KeyBinding::new("escape", CloseHistory, Some("DraftnoteHistory > Input")),
            KeyBinding::new("escape", shell::DismissShellPopup, Some("DraftnotePopup")),
            KeyBinding::new(
                "escape",
                shell::DismissShellPopup,
                Some("DraftnotePopup > Input"),
            ),
            KeyBinding::new("tab", TagTab, Some("DraftnoteTag")),
            KeyBinding::new("backspace", TagBackspace, Some("DraftnoteTag")),
        ]);
        let preferences = match Preferences::load(backend.data_root()) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("UI preferences: {error}");
                Preferences::default()
            }
        };
        let theme_error = style::apply_theme(preferences.dark, Some(window), cx).err();
        if let Some(error) = &theme_error {
            eprintln!("UI theme: {error}");
        }
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("markdown")
                .soft_wrap(true)
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search notes"));
        let tag_input = cx.new(|cx| InputState::new(window, cx).placeholder("Add tag…"));
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in note"));
        let mut result = Self {
            #[cfg(target_os = "windows")]
            menu_bar: gpui_kit::component::menu::AppMenuBar::new(cx),
            backend,
            notes,
            current: None,
            editor,
            search,
            tag_input,
            find_input,
            editor_subscription: None,
            editor_marks: None,
            editor_filetype: String::new(),
            subscriptions: Vec::new(),
            view: "all".into(),
            tags: Vec::new(),
            tag_baseline: Vec::new(),
            body_baseline: String::new(),
            selected: HashSet::new(),
            anchor: None,
            list_focus: cx.focus_handle(),
            nav_focus: cx.focus_handle(),
            dirty: false,
            revision: 0,
            loading: false,
            load_invalidated: false,
            load_epoch: 0,
            save_task: None,
            push_task: None,
            load_task: None,
            reload_task: None,
            poll_task: None,
            error: theme_error,
            status: "Local notes".into(),
            font_size: preferences.font_size,
            dark: preferences.dark,
            find_open: true,
            context_open: false,
            popup: None,
            preview_open: false,
            preview_document: None,
            preview_task: None,
            preview_control: None,
            preview_epoch: 0,
            settings: None,
            history: None,
            file_busy: false,
            file_task: None,
            panels: PanelLayout::default(),
            resizing: None,
        };
        result.subscriptions.push(cx.subscribe_in(
            &result.search,
            window,
            |v, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    v.reload(window, cx);
                }
            },
        ));
        result.subscriptions.push(cx.subscribe_in(
            &result.tag_input,
            window,
            |v, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                    || (matches!(event, InputEvent::Change)
                        && v.tag_input.read(cx).value().ends_with(','))
                {
                    v.commit_tag(window, cx);
                }
            },
        ));
        result.subscriptions.push(cx.subscribe_in(
            &result.find_input,
            window,
            |v, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = v.find_input.read(cx).value().to_string();
                    v.editor
                        .update(cx, |editor, cx| editor.set_search_query(query, true, cx));
                    cx.notify();
                } else if let InputEvent::PressEnter { shift, .. } = event {
                    v.find_next(*shift, window, cx);
                }
            },
        ));
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |v, cx| v.finish_editing(cx).is_ok())
                .unwrap_or(true)
        });
        result.install_editor("".into(), "", false, window, cx);
        result
            .editor
            .update(cx, |editor, cx| editor.focus(window, cx));
        if let Some(first) = result.visible().first() {
            result.open_note(first.id.clone(), window, cx);
        }
        result.backend.start_autosync();
        result.poll_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                if this
                    .update_in(cx, |v, window, cx| v.poll(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        result
    }

    fn readonly(&self) -> bool {
        self.loading || self.current.as_ref().is_some_and(|n| n.trashed)
    }

    fn visible(&self) -> Vec<NoteMeta> {
        self.notes
            .iter()
            .filter(|n| {
                if self.view == "trash" {
                    n.trashed
                } else if n.trashed {
                    false
                } else if self.view == "untagged" {
                    n.tags.is_empty()
                } else if let Some(tag) = self.view.strip_prefix("tag:") {
                    n.tags.iter().any(|t| t == tag)
                } else {
                    true
                }
            })
            .cloned()
            .collect()
    }

    fn install_editor(
        &mut self,
        body: String,
        filetype: &str,
        readonly: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folds = if filetype == "json" {
            crate::json_folding::nested_byte_ranges(&body)
        } else {
            Vec::new()
        };
        let language = match filetype {
            "sh" => style::SHELL_EDITOR_LANGUAGE,
            "json" => "json",
            _ => "markdown",
        };
        let palette = crate::appearance::Palette::for_dark(self.dark);
        let markdown_styles = if ["", "md", "markdown"].contains(&filetype) {
            match style::markdown_styles(self.dark) {
                Ok(styles) => Some(styles),
                Err(error) => {
                    self.error = Some(error);
                    None
                }
            }
        } else if filetype == "sh" {
            match style::shell_styles(self.dark) {
                Ok(styles) => Some(styles),
                Err(error) => {
                    self.error = Some(error);
                    None
                }
            }
        } else {
            None
        };
        self.editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language(language)
                .soft_wrap(true)
                .auto_close(false)
                .indent_guides(false)
                .folding(filetype == "json")
                .line_number(true)
                .default_value(body);
            editor.set_readonly(readonly, cx);
            editor.set_content_padding(
                gpui_kit::Edges {
                    top: px(4.),
                    right: px(2.),
                    bottom: px(4.),
                    left: px(6.),
                },
                cx,
            );
            editor.set_body_line_height(px(self.font_size * 1.65), cx);
            editor.set_gutter_font_size(px(13.), cx);
            editor.set_gutter_layout(px(20.), px(5.), px(3.), px(8.), px(1.), cx);
            editor.set_gutter_foreground(style::color(palette.gutter_text), cx);
            editor.set_gutter_active_foreground(style::color(palette.gutter_text), cx);
            editor.set_search_match_style(
                style::color(palette.find_hl),
                style::color(palette.find_hl_text),
                cx,
            );
            if let Some(styles) = markdown_styles {
                editor.set_highlight_style_resolver(styles, cx);
            }
            if ["", "md", "markdown"].contains(&filetype) {
                editor.set_first_line_typography(1.5, gpui_kit::FontWeight::BOLD, cx);
            } else {
                editor.clear_first_line_typography(cx);
            }
            if filetype == "json" {
                editor.set_fold_gutter_typography(px(14.), px(19.6), px(18.4375), cx);
                editor.set_byte_fold_provider(crate::json_folding::container_byte_ranges, cx);
                editor.set_byte_folded_ranges(folds, cx);
            }
            editor
        });
        self.editor_subscription =
            Some(
                cx.subscribe_in(&self.editor, window, |v, _, event, window, cx| {
                    if matches!(event, InputEvent::Change) && !v.readonly() {
                        v.changed(window, cx);
                    }
                }),
            );
        self.editor_filetype = filetype.into();
        self.apply_editor_syntax(cx);
        self.editor_marks = Some(
            self.editor
                .update(cx, |e, cx| e.create_decorations_collection(Vec::new(), cx)),
        );
        self.refresh_editor_marks(cx);
        if self.find_open {
            let query = self.find_input.read(cx).value().to_string();
            self.editor
                .update(cx, |editor, cx| editor.set_search_query(query, true, cx));
        }
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_editor_marks(cx);
        self.dirty = true;
        self.revision = self.backend.reserve_edit();
        self.status = "Unsaved".into();
        self.save_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            if let Err(error) = this.update_in(cx, |v, window, cx| v.save(window, cx)) {
                eprintln!("Save window: {error}");
            }
        }));
        self.schedule_push(window, cx);
        cx.notify();
    }

    fn flush_current(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.file_busy {
            let error = "Wait for import/export to finish".to_string();
            self.error = Some(error.clone());
            cx.notify();
            return Err(error);
        }
        if !self.dirty || self.readonly() {
            return Ok(());
        }
        let body = self.editor.read(cx).value().to_string();
        let title = note::first_line_title(&body);
        let result = if let Some(current) = &self.current {
            self.backend.save_revision(
                current.id.clone(),
                self.revision,
                title,
                self.tags.clone(),
                body,
            )
        } else if body.trim().is_empty() {
            self.dirty = false;
            return Ok(());
        } else {
            self.backend
                .create_note(title, self.tags.clone(), body)
                .map(Some)
        };
        match result {
            Ok(Some(note)) => {
                self.tag_baseline = note.tags.clone();
                self.body_baseline = note.body.clone();
                self.current = Some(note);
                self.dirty = false;
                self.status = "Saved locally".into();
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(error) => {
                self.error = Some(error.clone());
                cx.notify();
                Err(error)
            }
        }
    }

    fn finish_editing(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.readonly() {
            let tag = self
                .tag_input
                .read(cx)
                .value()
                .trim()
                .trim_end_matches(',')
                .trim()
                .to_string();
            if !tag.is_empty() && !self.tags.contains(&tag) {
                self.tags.push(tag);
                self.dirty = true;
                self.revision = self.backend.reserve_edit();
            }
        }
        self.flush_current(cx)
    }

    fn flush_pending(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.flush_current(cx)?;
        if self.push_task.take().is_some() {
            if let Some(note) = &self.current {
                self.backend.push_saved(note.id.clone());
            }
        }
        Ok(())
    }

    fn commit_tag(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.readonly() {
            return false;
        }
        let value = self
            .tag_input
            .read(cx)
            .value()
            .trim()
            .trim_end_matches(',')
            .trim()
            .to_string();
        if value.is_empty() {
            return false;
        }
        if !self.tags.contains(&value) {
            self.tags.push(value);
        }
        self.tag_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.changed(window, cx);
        true
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.flush_current(cx).is_ok() {
            self.reload(window, cx);
        }
    }

    fn schedule_push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.current.as_ref().map(|n| n.id.clone());
        let epoch = self.load_epoch;
        self.push_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let job = this.update_in(cx, |v, _, cx| {
                let same = target.as_ref() == v.current.as_ref().map(|n| &n.id)
                    || (target.is_none() && epoch == v.load_epoch);
                if same {
                    v.flush_current(cx)?;
                }
                Ok::<_, String>((
                    v.backend.clone(),
                    target.or_else(|| {
                        if epoch == v.load_epoch {
                            v.current.as_ref().map(|n| n.id.clone())
                        } else {
                            None
                        }
                    }),
                ))
            });
            let Ok(Ok((backend, Some(id)))) = job else {
                return;
            };
            if !backend.configured() {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move { backend.runtime().block_on(backend.push_note(id)) })
                .await;
            if let Err(error) = this.update_in(cx, |v, window, cx| {
                match result {
                    Ok(_) => v.status = "Synced".into(),
                    Err(error) => v.error = Some(error),
                }
                v.reload(window, cx);
            }) {
                eprintln!("Push window: {error}");
            }
        }));
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let query = self.search.read(cx).value().to_string();
        self.reload_task = Some(cx.spawn_in(window, async move |this, cx| {
            let expected = query.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    if query.is_empty() {
                        backend.list_notes()
                    } else {
                        backend.search_notes(query)
                    }
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, _, cx| {
                if v.search.read(cx).value().as_ref() != expected {
                    return;
                }
                match result {
                    Ok(notes) => v.notes = notes,
                    Err(error) => v.error = Some(error),
                }
                cx.notify();
            }) {
                eprintln!("Reload window: {error}");
            }
        }));
    }

    fn open_note(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.popup = None;
        self.context_open = false;
        self.commit_tag(window, cx);
        if self.flush_pending(cx).is_err() {
            return;
        }
        self.load_epoch += 1;
        let epoch = self.load_epoch;
        self.loading = true;
        self.load_invalidated = false;
        self.context_open = false;
        let backend = self.backend.clone();
        self.load_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { backend.load_note(id) })
                .await;
            if let Err(error) = this.update_in(cx, |v, window, cx| {
                v.complete_open(epoch, result, window, cx);
            }) {
                eprintln!("Open window: {error}");
            }
        }));
        cx.notify();
    }

    fn complete_open(
        &mut self,
        epoch: u64,
        result: Result<Note, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.load_epoch != epoch {
            return;
        }
        if self.load_invalidated {
            if let Ok(note) = &result {
                self.open_note(note.id.clone(), window, cx);
                return;
            }
        }
        self.loading = false;
        match result {
            Ok(note) => {
                self.tags = note.tags.clone();
                self.tag_baseline = note.tags.clone();
                self.body_baseline = note.body.clone();
                self.dirty = false;
                self.error = None;
                self.install_editor(note.body.clone(), &note.filetype, note.trashed, window, cx);
                self.current = Some(note);
                if self.preview_open {
                    self.refresh_preview(window, cx);
                }
                if window.focused(cx).is_none() {
                    self.editor.update(cx, |e, cx| e.focus(window, cx));
                }
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.popup = None;
        self.context_open = false;
        self.commit_tag(window, cx);
        if self.flush_pending(cx).is_err() {
            return;
        }
        self.load_epoch += 1;
        self.load_task = None;
        self.loading = false;
        self.current = None;
        self.tags.clear();
        self.tag_baseline.clear();
        self.body_baseline.clear();
        self.selected.clear();
        self.dirty = false;
        self.reset_preview();
        self.install_editor(String::new(), "", false, window, cx);
        self.editor
            .update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
    }

    fn click_note(
        &mut self,
        note: NoteMeta,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        if modifiers.shift {
            let visible = self.visible();
            let from = self
                .anchor
                .as_ref()
                .and_then(|id| visible.iter().position(|n| &n.id == id));
            let to = visible.iter().position(|n| n.id == note.id);
            if let (Some(a), Some(b)) = (from, to) {
                self.selected = visible[a.min(b)..=a.max(b)]
                    .iter()
                    .map(|n| n.id.clone())
                    .collect();
            }
        } else if modifiers.platform || modifiers.control {
            if !self.selected.remove(&note.id) {
                self.selected.insert(note.id.clone());
            }
            self.anchor = Some(note.id);
        } else {
            self.selected.clear();
            self.anchor = Some(note.id.clone());
            self.open_note(note.id, window, cx);
        }
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn navigate_notes(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.visible();
        if visible.is_empty() {
            return;
        }
        let index = self
            .current
            .as_ref()
            .and_then(|current| visible.iter().position(|n| n.id == current.id));
        let next = index
            .map(|i| (i as isize + delta).clamp(0, visible.len() as isize - 1) as usize)
            .unwrap_or(if delta > 0 { 0 } else { visible.len() - 1 });
        self.selected.clear();
        self.anchor = Some(visible[next].id.clone());
        self.open_note(visible[next].id.clone(), window, cx);
    }

    fn navigate_nav(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let mut views = vec!["all".to_string(), "trash".into()];
        let tags: BTreeSet<_> = self
            .notes
            .iter()
            .filter(|n| !n.trashed)
            .flat_map(|n| n.tags.iter())
            .collect();
        views.extend(tags.into_iter().map(|tag| format!("tag:{tag}")));
        views.push("untagged".into());
        let index = views.iter().position(|v| v == &self.view);
        let next = index
            .map(|i| (i as isize + delta).clamp(0, views.len() as isize - 1) as usize)
            .unwrap_or(if delta > 0 { 0 } else { views.len() - 1 });
        self.view = views[next].clone();
        self.selected.clear();
        window.focus(&self.nav_focus, cx);
        cx.notify();
    }

    fn action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.popup = None;
        self.context_open = false;
        self.commit_tag(window, cx);
        if self.flush_current(cx).is_err() {
            return;
        }
        let Some(current) = self.current.clone() else {
            return;
        };
        let ids = if self.selected.len() > 1 && self.selected.contains(&current.id) {
            self.selected.iter().cloned().collect()
        } else {
            vec![current.id.clone()]
        };
        let result = (|| -> Result<(), String> {
            match action {
                "pin" => self
                    .backend
                    .set_pinned(current.id.clone(), !current.pinned)?,
                "duplicate" => {
                    self.backend.duplicate_note(current.id.clone())?;
                }
                "trash" | "restore" => {
                    for id in &ids {
                        self.backend.set_trashed(id.clone(), action == "trash")?;
                    }
                }
                "delete" => {
                    for id in &ids {
                        self.backend.delete_note(id.clone())?;
                        if self.backend.configured() {
                            let backend = self.backend.clone();
                            let id = id.clone();
                            cx.background_executor()
                                .spawn(async move {
                                    if let Err(error) =
                                        backend.runtime().block_on(backend.push_delete(id))
                                    {
                                        eprintln!("Delete sync: {error}");
                                    }
                                })
                                .detach();
                        }
                    }
                }
                "md" | "json" | "sh" => self.backend.set_note_file_type(
                    current.id.clone(),
                    if action == "md" {
                        String::new()
                    } else {
                        action.into()
                    },
                )?,
                _ => return Err("Unknown note action".into()),
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                if ["trash", "restore", "delete"].contains(&action) {
                    self.selected.clear();
                }
                self.context_open = false;
                if ["trash", "delete"].contains(&action) {
                    self.reset_preview();
                    self.current = None;
                    self.install_editor(String::new(), "", false, window, cx);
                    self.tags.clear();
                    self.tag_baseline.clear();
                    self.body_baseline.clear();
                } else {
                    self.open_note(current.id, window, cx);
                }
                self.reload(window, cx);
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn action_on(&mut self, id: String, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_tag(window, cx);
        if self.current.as_ref().is_none_or(|n| n.id != id) || self.loading {
            if self.flush_current(cx).is_err() {
                return;
            }
            match self.backend.load_note(id) {
                Ok(note) => {
                    self.load_epoch += 1;
                    self.load_task = None;
                    self.loading = false;
                    self.tags = note.tags.clone();
                    self.tag_baseline = note.tags.clone();
                    self.body_baseline = note.body.clone();
                    self.install_editor(
                        note.body.clone(),
                        &note.filetype,
                        note.trashed,
                        window,
                        cx,
                    );
                    self.current = Some(note);
                }
                Err(error) => {
                    self.error = Some(error);
                    cx.notify();
                    return;
                }
            }
        }
        if action == "history" {
            self.open_history(window, cx);
        } else {
            self.action(action, window, cx);
        }
    }

    fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = true;
        let query = self.find_input.read(cx).value().to_string();
        self.editor
            .update(cx, |editor, cx| editor.set_search_query(query, true, cx));
        self.find_input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_tag(window, cx);
        if self.flush_current(cx).is_err() {
            return;
        }
        self.preview_open = !self.preview_open;
        self.apply_editor_syntax(cx);
        if self.preview_open {
            self.refresh_preview(window, cx);
        } else {
            if let Some(control) = self.preview_control.take() {
                control.cancel();
            }
            self.editor.update(cx, |e, cx| e.focus(window, cx));
        }
        cx.notify();
    }

    fn reset_preview(&mut self) {
        self.preview_open = false;
        self.preview_epoch += 1;
        if let Some(control) = self.preview_control.take() {
            control.cancel();
        }
        self.preview_task = None;
        self.preview_document = None;
    }

    fn refresh_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.preview_open {
            return;
        }
        if let Some(control) = self.preview_control.take() {
            control.cancel();
        }
        self.preview_epoch += 1;
        self.preview_document = None;
        let epoch = self.preview_epoch;
        let control = merman::OperationControl::new().with_deadline(Duration::from_secs(5));
        self.preview_control = Some(control.clone());
        let body = self.editor.read(cx).value().to_string();
        let kind = self
            .current
            .as_ref()
            .map(|n| n.filetype.clone())
            .unwrap_or_default();
        let dark = self.dark;
        self.preview_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    crate::preview::render_document_serialized(&body, &kind, dark, control).await
                })
                .await;
            if let Err(error) = this.update_in(cx, |v, _, cx| {
                if v.preview_epoch != epoch || !v.preview_open {
                    return;
                }
                match result {
                    Ok(document) => {
                        let images = document
                            .diagrams
                            .into_iter()
                            .map(|(code, svg)| {
                                (
                                    code,
                                    svg.map(|svg| {
                                        Arc::new(gpui_kit::Image::from_bytes(
                                            gpui_kit::ImageFormat::Svg,
                                            svg.into_bytes(),
                                        ))
                                    }),
                                )
                            })
                            .collect();
                        v.preview_document = Some(PreviewDocument {
                            source: document.source,
                            diagrams: Arc::new(images),
                        });
                    }
                    Err(error) => v.error = Some(error),
                }
                cx.notify();
            }) {
                eprintln!("Preview window: {error}");
            }
        }));
    }

    fn render_preview(&self, content_width: gpui_kit::Pixels) -> gpui_kit::AnyElement {
        let Some(document) = &self.preview_document else {
            return div().p_3().child("Rendering preview…").into_any_element();
        };
        let images = document.diagrams.clone();
        let diagram_font_size = self.font_size;
        let mode = preview_style::PreviewMode::for_filetype(&self.editor_filetype);
        let text_style = match mode {
            preview_style::PreviewMode::Markdown => {
                preview_style::preview_style(self.font_size, self.dark)
            }
            preview_style::PreviewMode::CodeNote => {
                preview_style::preview_style_for_mode(self.font_size, self.dark, mode)
            }
        };
        let preview = TextView::markdown("note-preview", document.source.clone())
            .style(text_style.with_css_block_width(content_width))
            .selectable(true)
            .scrollable(false)
            .markdown_block_parser(move |node, _| {
                let markdown_ast::Node::Code(code) = node else {
                    return None;
                };
                if code.lang.as_deref() != Some("mermaid") {
                    return None;
                }
                let image = images
                    .get(&code.value)
                    .cloned()
                    .unwrap_or_else(|| Err("Diagram rendering is not available".into()));
                Some(
                    MarkdownNode::new("mermaid", image)
                        .text(code.value.clone())
                        .accessibility_label("Mermaid diagram"),
                )
            })
            .markdown_block_renderer("mermaid", move |node, window, _| {
                let id = gpui_kit::SharedString::from(format!(
                    "diagram-{}",
                    node.source_range().map(|r| r.start).unwrap_or(0)
                ));
                match node.data::<Result<Arc<gpui_kit::Image>, String>>() {
                    Some(Ok(image)) => {
                        let line = window.text_system().shape_line(
                            " ".into(),
                            px(diagram_font_size),
                            &[gpui_kit::TextRun {
                                len: 1,
                                font: gpui_kit::font(fonts::MONO),
                                color: gpui_kit::black(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }],
                            None,
                        );
                        let gap = geometry::mermaid_baseline_gap(
                            diagram_font_size,
                            line.ascent,
                            line.descent,
                        );
                        div()
                            .id(id)
                            .role(gpui_kit::Role::Image)
                            .aria_label("Mermaid diagram")
                            .w_full()
                            .flex()
                            .justify_center()
                            .pt(px(12.))
                            .pb(px(12.) + gap)
                            .child(gpui_kit::img(image.clone()).max_w_full())
                            .into_any_element()
                    }
                    Some(Err(error)) => div().child(format!("Mermaid: {error}")).into_any_element(),
                    None => div().child("Invalid diagram data").into_any_element(),
                }
            })
            .on_link_click(|url, _, _, cx| {
                if let Ok(parsed) = url::Url::parse(url.as_ref())
                    && ["http", "https", "mailto"].contains(&parsed.scheme())
                {
                    cx.open_url(url);
                }
            })
            .text_size(px(self.font_size))
            .font_family(fonts::UI)
            .line_height(gpui_kit::relative(1.65))
            .pt(px(12.))
            .px(px(12.))
            .pb(px(12.))
            .w_full();
        div()
            .id("note-preview-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(preview)
            .into_any_element()
    }

    fn find_next(&mut self, backward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            if backward {
                editor.previous_search_match(cx);
            } else {
                editor.next_search_match(cx);
            }
            editor.focus(window, cx);
        });
        cx.notify();
    }

    fn refresh_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.current.clone() else {
            return;
        };
        match self.backend.load_note(current.id) {
            Ok(mut note) => {
                let remote_tags = note.tags.clone();
                let remote_body = note.body.clone();
                if self.dirty {
                    let local_body = self.editor.read(cx).value();
                    note.body = if local_body.as_ref() == self.body_baseline {
                        note.body
                    } else if note.body == self.body_baseline {
                        local_body.to_string()
                    } else {
                        crate::conflict::merge(&local_body, &note.body)
                    };
                    let base_tags = &self.tag_baseline;
                    note.tags
                        .retain(|tag| !base_tags.contains(tag) || self.tags.contains(tag));
                    for tag in &self.tags {
                        if !base_tags.contains(tag) && !note.tags.contains(tag) {
                            note.tags.push(tag.clone());
                        }
                    }
                }
                let dirty = self.dirty;
                self.tags = note.tags.clone();
                self.tag_baseline = remote_tags;
                self.body_baseline = remote_body;
                self.install_editor(note.body.clone(), &note.filetype, note.trashed, window, cx);
                self.current = Some(note);
                if dirty {
                    self.changed(window, cx);
                }
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() || self.history.is_some() {
            return;
        }
        match self.backend.events() {
            Ok(events) => {
                if events.is_empty() {
                    return;
                }
                let refresh = events.iter().any(|e| {
                    e.name == "notes-changed"
                        || e.name == "note-body-changed"
                        || e.name == "documents-invalidated"
                });
                let invalidated = events.iter().any(|e| e.name == "documents-invalidated");
                if refresh && self.loading {
                    self.load_invalidated = true;
                }
                for event in events {
                    if event.name == "sync-error" {
                        self.error = Some(
                            event
                                .data
                                .get("message")
                                .and_then(|x| x.as_str())
                                .unwrap_or("Sync failed")
                                .into(),
                        );
                    } else if event.name == "note-body-changed"
                        && event.data.as_str() == self.current.as_ref().map(|n| n.id.as_str())
                    {
                        self.refresh_current(window, cx);
                    }
                }
                if refresh {
                    if invalidated && !self.loading {
                        self.refresh_current(window, cx);
                    }
                    self.reload(window, cx);
                }
                cx.notify();
            }
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn persist_preferences(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = (Preferences {
            dark: self.dark,
            font_size: self.font_size,
        })
        .save(self.backend.data_root())
        {
            self.error = Some(format!("Preferences: {error}"));
        }
        cx.notify();
    }

    fn adjust_font(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.font_size = (self.font_size + delta).clamp(11., 28.);
        self.editor.update(cx, |editor, cx| {
            editor.set_body_line_height(px(self.font_size * 1.65), cx);
        });
        self.persist_preferences(cx);
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        if let Err(error) = style::apply_theme(self.dark, Some(window), cx) {
            self.error = Some(error);
        }
        self.apply_editor_syntax(cx);
        self.persist_preferences(cx);
        let palette = crate::appearance::Palette::for_dark(self.dark);
        let markdown_styles = if ["", "md", "markdown"].contains(&self.editor_filetype.as_str()) {
            match style::markdown_styles(self.dark) {
                Ok(styles) => Some(styles),
                Err(error) => {
                    self.error = Some(error);
                    None
                }
            }
        } else if self.editor_filetype == "sh" {
            match style::shell_styles(self.dark) {
                Ok(styles) => Some(styles),
                Err(error) => {
                    self.error = Some(error);
                    None
                }
            }
        } else {
            None
        };
        self.editor.update(cx, |editor, cx| {
            editor.set_gutter_foreground(style::color(palette.gutter_text), cx);
            editor.set_gutter_active_foreground(style::color(palette.gutter_text), cx);
            editor.set_search_match_style(
                style::color(palette.find_hl),
                style::color(palette.find_hl_text),
                cx,
            );
            if let Some(styles) = markdown_styles {
                editor.set_highlight_style_resolver(styles, cx);
            }
        });
        self.refresh_editor_marks(cx);
        self.refresh_preview(window, cx);
    }

    fn apply_editor_syntax(&mut self, cx: &mut Context<Self>) {
        let mode = if self.preview_open {
            "code"
        } else {
            &self.editor_filetype
        };
        if let Err(error) = style::apply_editor_syntax(self.dark, mode, cx) {
            eprintln!("Editor syntax: {error}");
            self.error = Some(error);
        }
    }

    fn refresh_editor_marks(&self, cx: &mut Context<Self>) {
        use crate::editor_marks::MarkKind;
        let Some(collection) = &self.editor_marks else {
            return;
        };
        let body = self.editor.read(cx).value();
        let colors = crate::appearance::Palette::for_dark(self.dark);
        let marks = crate::editor_marks::line_marks(&body, &self.editor_filetype)
            .into_iter()
            .map(|mark| {
                let style = match mark.kind {
                    MarkKind::Title => gpui_kit::HighlightStyle {
                        font_weight: Some(gpui_kit::FontWeight::BOLD),
                        ..Default::default()
                    },
                    MarkKind::ConflictMarker => gpui_kit::HighlightStyle {
                        font_weight: Some(gpui_kit::FontWeight::BOLD),
                        color: Some(style::color(colors.conflict_marker_fg)),
                        background_color: Some(style::color(colors.conflict_marker_bg)),
                        ..Default::default()
                    },
                    MarkKind::ConflictBody => gpui_kit::HighlightStyle {
                        background_color: Some(style::color(colors.conflict_body_bg)),
                        ..Default::default()
                    },
                };
                TextDecoration::new(mark.range, style)
            })
            .collect();
        collection.set(marks, cx);
    }
}

impl gpui_kit::Render for NotesWindow {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        if self.settings.is_some() || self.history.is_some() || self.file_busy {
            self.popup = None;
            self.context_open = false;
        }
        let workspace = self.render_shell(window, cx);
        #[cfg(target_os = "macos")]
        return workspace;
        #[cfg(target_os = "windows")]
        div()
            .id("windows-workspace")
            .size_full()
            .flex()
            .flex_col()
            .font_family(fonts::UI)
            .bg(style::color(
                crate::appearance::Palette::for_dark(self.dark).toolbar_bg,
            ))
            .map(|root| Self::shell_actions(root, cx))
            .on_action(cx.listener(|_, _: &menus::About, window, cx| {
                menus::about_panel(window, cx);
                cx.stop_propagation();
            }))
            .child(
                div()
                    .w_full()
                    .h(px(30.))
                    .flex_shrink_0()
                    .child(self.menu_bar.clone()),
            )
            .child(div().flex_1().min_h_0().min_w_0().child(workspace))
            .into_any_element()
    }
}
