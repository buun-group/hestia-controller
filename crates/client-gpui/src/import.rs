//! Importing a manifest, as the window holds it: the file the owner chose, the daemon's plan for it, and what came of
//! applying it. The plan always comes first. Steps that change what runs need a second press to confirm, the same as
//! a destructive action, and only then does the client send `confirmed: true`.

use std::path::{Path, PathBuf};

use gpui::{AppContext, Context, Entity, PathPromptOptions};
use hestia_proto::{ImportReport, ImportRequest};

use crate::api::ClientError;
use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

/// Where an import stands.
pub enum Stage {
    /// The daemon is checking the file.
    Planning,
    /// The plan, waiting for Apply.
    Planned(ImportReport),
    /// The daemon is applying this plan.
    Applying(ImportReport),
    /// What came of applying it.
    Applied(ImportReport),
}

/// One manifest being imported.
pub struct Import {
    /// The file's name, for the heading.
    pub file: String,
    /// The manifest, as read.
    pub yaml: String,
    /// Where it stands.
    pub stage: Stage,
    /// True once Apply was pressed for a plan that needs confirming; the next press applies.
    pub arming: bool,
    /// The reveal code field, once the daemon asked for the code.
    pub code: Option<Entity<TextInput>>,
    /// The last thing that went wrong.
    pub error: Option<String>,
}

impl Workspace {
    /// Asks for a manifest file, then plans it.
    pub fn choose_manifest(&mut self, cx: &mut Context<Self>) {
        self.connections.error = None;
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(copy::IMPORT_PROMPT.into()) });
        cx.spawn(async move |this, cx| {
            let path = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => None,
                Ok(Err(_)) | Err(_) => {
                    let _ = this.update(cx, |this, cx| {
                        this.connections.error = Some(copy::NO_FILE_PICKER.to_owned());
                        cx.notify();
                    });
                    None
                }
            };
            let Some(path) = path else { return };
            let _ = this.update(cx, |this, cx| this.read_manifest(path, cx));
        })
        .detach();
    }

    /// Plans the manifest at the path typed in the path field.
    pub fn import_typed_path(&mut self, cx: &mut Context<Self>) {
        let Some(field) = &self.connections.manifest_path else { return };
        let typed = field.read(cx).text().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        self.connections.error = None;
        let path = match (typed.strip_prefix("~/"), std::env::var_os("HOME")) {
            (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => PathBuf::from(typed),
        };
        self.read_manifest(path, cx);
    }

    fn read_manifest(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.import = Some(Import { file: name(&path), yaml: String::new(), stage: Stage::Planning, arming: false, code: None, error: None });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move { std::fs::read_to_string(&path).map(|yaml| (name(&path), yaml)) }).await;
            let _ = this.update(cx, |this, cx| match read {
                Ok((file, yaml)) => this.plan_manifest(file, yaml, cx),
                Err(error) => {
                    this.import = None;
                    this.connections.error = Some(copy::unreadable_file(&error.to_string()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn plan_manifest(&mut self, file: String, yaml: String, cx: &mut Context<Self>) {
        self.import = Some(Import { file, yaml: yaml.clone(), stage: Stage::Planning, arming: false, code: None, error: None });
        self.send_manifest(ImportRequest { yaml, apply: false, confirmed: false, code: None }, cx);
    }

    /// Applies the planned manifest. When the plan holds steps that change what runs, the first press arms and the
    /// second confirms.
    pub fn apply_manifest(&mut self, cx: &mut Context<Self>) {
        let Some(import) = &mut self.import else { return };
        let Stage::Planned(plan) = &import.stage else { return };
        let confirming = plan.needs_confirmation();
        if confirming && !import.arming {
            import.arming = true;
            cx.notify();
            return;
        }
        let code = import.code.take().map(|field| field.read(cx).text().trim().to_owned()).filter(|code| !code.is_empty());
        let request = ImportRequest { yaml: import.yaml.clone(), apply: true, confirmed: confirming, code };
        import.error = None;
        import.stage = Stage::Applying(plan.clone());
        import.arming = false;
        self.send_manifest(request, cx);
    }

    /// Closes the import card.
    pub fn close_import(&mut self, cx: &mut Context<Self>) {
        self.import = None;
        cx.notify();
    }

    fn send_manifest(&mut self, request: ImportRequest, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let applying = request.apply;
            let answered = cx.background_executor().spawn(async move { api.import(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(import) = &mut this.import {
                    match answered {
                        Ok(report) if applying && report.applied => import.stage = Stage::Applied(report),
                        Ok(report) => import.stage = Stage::Planned(report),
                        Err(ClientError::Locked(why)) if let Stage::Applying(plan) = &import.stage => {
                            // Nothing was applied. The plan comes back, already confirmed, with a field for the code.
                            import.stage = Stage::Planned(plan.clone());
                            import.arming = true;
                            import.code = Some(cx.new(|cx| TextInput::new(copy::ENTER_CODE, true, cx)));
                            import.error = Some(why);
                        }
                        Err(error) => {
                            import.error = Some(error.to_string());
                            if matches!(import.stage, Stage::Planning) {
                                this.import = None;
                                this.connections.error = Some(error.to_string());
                            } else {
                                import.stage = Stage::Planned(ImportReport { applied: false, steps: Vec::new() });
                            }
                        }
                    }
                }
                if applying {
                    this.refresh_connections(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}
