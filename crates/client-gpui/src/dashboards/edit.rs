//! Changing a dashboard on the canvas: a draft of it, the widget chosen, the inspector's text fields, and each change
//! saved to the daemon a moment after the last one, which writes the YAML. A refused save shows what to fix and keeps
//! the draft, so nothing typed is lost.

use std::time::Duration;

use gpui::{AppContext, Context, Entity, Subscription, Task};
use hestia_proto::{Dashboard, Widget};

use super::shape::{self, Kind};
use crate::copy;
use crate::input::TextInput;
use crate::workspace::Workspace;

/// How long after the last change the draft is saved.
const SAVE_AFTER: Duration = Duration::from_millis(400);

/// The open dashboard while it is changed on the canvas.
pub struct Editing {
    /// The dashboard's id.
    pub id: String,
    /// The dashboard as changed so far; the canvas draws this.
    pub draft: Dashboard,
    /// The widget the inspector shows, by place; none shows the add list and the page's own settings.
    pub chosen: Option<usize>,
    /// True while the add slot shows the widget types to pick from.
    pub adding: bool,
    /// True while the panel is tucked away to give the page room; choosing a widget brings it back.
    pub tucked: bool,
    /// The page's name.
    pub name: Entity<TextInput>,
    /// The chosen widget's title.
    pub title: Entity<TextInput>,
    /// The chosen widget's name filter.
    pub filter: Entity<TextInput>,
    /// The chosen text widget's words.
    pub words: Entity<TextInput>,
    /// True from a change until the daemon has it.
    pub unsaved: bool,
    _typing: [Subscription; 4],
    save: Option<Task<()>>,
}

/// Which text field changed.
#[derive(Clone, Copy)]
enum Field {
    Name,
    Title,
    Filter,
    Words,
}

impl Workspace {
    /// Turns the canvas into the editor for the open dashboard.
    pub fn edit_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.dashboards.open.as_ref() else { return };
        let (id, draft) = (doc.info.id.clone(), doc.dashboard.clone());
        let name = cx.new(|cx| TextInput::new(copy::DASHBOARD_NAME, false, cx).with_text(&draft.name));
        let title = cx.new(|cx| TextInput::new(copy::FIELD_TITLE_PLACEHOLDER, false, cx));
        let filter = cx.new(|cx| TextInput::new(copy::FIELD_NAME_PLACEHOLDER, false, cx));
        let words = cx.new(|cx| TextInput::new(copy::FIELD_TEXT_PLACEHOLDER, false, cx));
        let typing = [
            Self::follow(&name, Field::Name, cx),
            Self::follow(&title, Field::Title, cx),
            Self::follow(&filter, Field::Filter, cx),
            Self::follow(&words, Field::Words, cx),
        ];
        self.dashboards.editing =
            Some(Editing { id, draft, chosen: None, adding: false, tucked: false, name, title, filter, words, unsaved: false, _typing: typing, save: None });
        self.dashboards.confirm_remove = false;
        cx.notify();
    }

    fn follow(input: &Entity<TextInput>, field: Field, cx: &mut Context<Self>) -> Subscription {
        cx.observe(input, move |this, input, cx| {
            let text = input.read(cx).text().to_owned();
            this.typed(field, text, cx);
        })
    }

    /// Puts what was typed into the draft, when it changes it.
    fn typed(&mut self, field: Field, text: String, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        let changed = match field {
            Field::Name => {
                let changed = editing.draft.name != text;
                editing.draft.name = text;
                changed
            }
            Field::Title => {
                let wanted = Some(text).filter(|text| !text.trim().is_empty());
                editing.chosen.and_then(|at| editing.draft.widgets.get_mut(at)).is_some_and(|widget| replace(shape::title_mut(widget), wanted))
            }
            Field::Filter => {
                let wanted = Some(text).filter(|text| !text.trim().is_empty());
                let select = editing.chosen.and_then(|at| editing.draft.widgets.get_mut(at)).and_then(shape::select_mut);
                select.is_some_and(|select| replace(&mut select.name, wanted))
            }
            Field::Words => match editing.chosen.and_then(|at| editing.draft.widgets.get_mut(at)) {
                Some(Widget::Text(note)) if note.text != text => {
                    note.text = text;
                    true
                }
                _ => false,
            },
        };
        if changed {
            self.save_draft_soon(cx);
        }
    }

    /// Leaves the editor, saving any change still waiting.
    pub fn stop_editing_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.take() else { return };
        if editing.unsaved {
            self.save_draft(editing.id, editing.draft, cx);
        }
        cx.notify();
    }

    /// Shows widget `at` in the inspector, or the add list for `None`.
    pub fn choose_widget(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        editing.chosen = at.filter(|at| *at < editing.draft.widgets.len());
        editing.adding = false;
        editing.tucked &= editing.chosen.is_none();
        let widget = editing.chosen.and_then(|at| editing.draft.widgets.get(at));
        let title = widget.and_then(|widget| shape::title(widget).cloned()).unwrap_or_default();
        let filter = widget.and_then(shape::select).and_then(|select| select.name.clone()).unwrap_or_default();
        let words = match widget {
            Some(Widget::Text(note)) => note.text.clone(),
            _ => String::new(),
        };
        // Filling the fields fires their observers, which find nothing changed.
        let (title_input, filter_input, words_input) = (editing.title.clone(), editing.filter.clone(), editing.words.clone());
        title_input.update(cx, |input, cx| input.set_text(&title, cx));
        filter_input.update(cx, |input, cx| input.set_text(&filter, cx));
        words_input.update(cx, |input, cx| input.set_text(&words, cx));
        cx.notify();
    }

    /// Opens or closes the add slot's list of widget types.
    pub fn toggle_adding(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        editing.adding = !editing.adding;
        cx.notify();
    }

    /// Tucks the panel away, or brings it back.
    pub fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        editing.tucked = !editing.tucked;
        cx.notify();
    }

    /// Adds a widget of type `kind` at the end of the page and chooses it.
    pub fn add_widget(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        let span = shape::scaled(if matches!(kind, Kind::Stat | Kind::Gauge) { 3 } else { 6 }, editing.draft.columns);
        editing.draft.widgets.push(shape::blank(kind, span));
        let at = editing.draft.widgets.len() - 1;
        self.choose_widget(Some(at), cx);
        self.save_draft_soon(cx);
    }

    /// Changes the chosen widget with `change`.
    pub fn change_widget(&mut self, change: impl FnOnce(&mut Widget), cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        let Some(widget) = editing.chosen.and_then(|at| editing.draft.widgets.get_mut(at)) else { return };
        change(widget);
        self.save_draft_soon(cx);
    }

    /// Changes the chosen widget's type, keeping what carries over.
    pub fn retype_widget(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.change_widget(|widget| *widget = shape::convert(widget, kind), cx);
        let chosen = self.dashboards.editing.as_ref().and_then(|editing| editing.chosen);
        self.choose_widget(chosen, cx);
    }

    /// Moves widget `at` one place earlier (`step` -1) or later (1).
    pub fn shift_widget(&mut self, at: usize, step: isize, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        if let Some(to) = shape::shift(&mut editing.draft.widgets, at, step) {
            if editing.chosen == Some(at) {
                editing.chosen = Some(to);
            } else if editing.chosen == Some(to) {
                editing.chosen = Some(at);
            }
            self.save_draft_soon(cx);
        }
    }

    /// Makes widget `at` one width narrower (`step` -1) or wider (1).
    pub fn resize_widget(&mut self, at: usize, step: i8, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        let columns = editing.draft.columns;
        let Some(widget) = editing.draft.widgets.get_mut(at) else { return };
        let span = widget.span().unwrap_or(columns);
        let next = shape::step_width(span, columns, step);
        if next != span {
            *shape::span_mut(widget) = Some(next);
            self.save_draft_soon(cx);
        }
    }

    /// Removes widget `at`.
    pub fn remove_widget(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        if at >= editing.draft.widgets.len() {
            return;
        }
        editing.draft.widgets.remove(at);
        let chosen = match editing.chosen {
            Some(chosen) if chosen == at => None,
            Some(chosen) if chosen > at => Some(chosen - 1),
            other => other,
        };
        self.choose_widget(chosen, cx);
        self.save_draft_soon(cx);
    }

    /// Saves the draft a moment after the last change, so a run of changes is one save.
    fn save_draft_soon(&mut self, cx: &mut Context<Self>) {
        self.refresh_dashboard_history(cx);
        let Some(editing) = self.dashboards.editing.as_mut() else { return };
        editing.unsaved = true;
        editing.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = this.update(cx, |this, cx| {
                let Some(editing) = this.dashboards.editing.as_mut() else { return };
                editing.unsaved = false;
                let (id, draft) = (editing.id.clone(), editing.draft.clone());
                this.save_draft(id, draft, cx);
            });
        }));
        cx.notify();
    }

    /// Sends `draft` to the daemon as dashboard `id`; its answer becomes the open dashboard, or says what to fix.
    fn save_draft(&mut self, id: String, draft: Dashboard, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let saved = cx.background_executor().spawn(async move { api.update_dashboard(&id, &draft) }).await;
            let _ = this.update(cx, |this, cx| {
                match saved {
                    Ok(doc) => {
                        this.dashboards.error = None;
                        if let Some(info) = this.dashboards.list.iter_mut().find(|info| info.id == doc.info.id) {
                            info.clone_from(&doc.info);
                        }
                        this.dashboards.open = Some(doc);
                    }
                    Err(error) => this.dashboards.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Sets `slot` to `value`, and says whether that changed it.
fn replace<T: PartialEq>(slot: &mut T, value: T) -> bool {
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}
