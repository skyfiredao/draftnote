use super::*;

enum Operation {
    Files,
    Folder,
    Export { view: String, format: &'static str },
}

impl NotesWindow {
    pub(super) fn choose_import(
        &mut self,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_prompt(
            if folder {
                Operation::Folder
            } else {
                Operation::Files
            },
            window,
            cx,
        );
    }

    pub(super) fn choose_export_for(
        &mut self,
        view: String,
        format: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_prompt(Operation::Export { view, format }, window, cx);
    }

    fn file_prompt(&mut self, operation: Operation, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_busy {
            return;
        }
        self.commit_tag(window, cx);
        if self.flush_current(cx).is_err() {
            return;
        }
        let files = matches!(operation, Operation::Files);
        let importing = !matches!(operation, Operation::Export { .. });
        let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files,
            directories: !files,
            multiple: files,
            prompt: Some(
                if files {
                    "Import notes (.md, .txt, .sh, .json)"
                } else if importing {
                    "Import note folder"
                } else {
                    "Choose export folder"
                }
                .into(),
            ),
        });
        self.file_busy = true;
        let backend = self.backend.clone();
        self.file_task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = match receiver.await {
                Ok(Ok(Some(paths))) => {
                    cx.background_executor()
                        .spawn(async move {
                            match operation {
                                Operation::Files => backend
                                    .import_files(
                                        paths
                                            .into_iter()
                                            .map(|p| p.to_string_lossy().into_owned())
                                            .collect(),
                                    )
                                    .map(|n| Some(format!("Imported {n} notes"))),
                                Operation::Folder => match paths.first() {
                                    Some(path) => backend
                                        .import_dir(path.to_string_lossy().into_owned())
                                        .map(|n| Some(format!("Imported {n} notes"))),
                                    None => Ok(None),
                                },
                                Operation::Export { view, format } => match paths.first() {
                                    Some(path) => backend
                                        .export(&path.to_string_lossy(), &view, format)
                                        .map(|n| Some(format!("Exported {n} notes"))),
                                    None => Ok(None),
                                },
                            }
                        })
                        .await
                }
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            if let Err(error) = this.update_in(cx, |v, window, cx| {
                v.file_busy = false;
                match result {
                    Ok(Some(message)) => v.status = message,
                    Ok(None) => {}
                    Err(error) => v.error = Some(error),
                }
                if importing {
                    v.reload(window, cx);
                }
                cx.notify();
            }) {
                eprintln!("File operation window: {error}");
            }
        }));
        cx.notify();
    }
}
