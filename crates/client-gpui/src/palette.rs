//! The command palette (Ctrl+K, Cmd+K on macOS): one search over every page, resource and command, and the open
//! resource's actions. Typing narrows the list by fuzzy match; the arrow keys move; Enter runs the chosen row.

use gpui::{AppContext, Context, Entity, Focusable, ScrollHandle, Subscription, Window};
use hestia_core::{ActionSpec, ResourceId};

use crate::assets::Icon;
use crate::chrome::Section;
use crate::copy;
use crate::input::TextInput;
use crate::theme::ThemePreference;
use crate::views::kit::kind_icon;
use crate::workspace::{Actions, Selection, Workspace};

/// The most rows shown at once.
const MAX_ROWS: usize = 60;
/// A match's bonus for starting a word, and for following the previous matched letter.
const WORD_START: i32 = 6;
const RUN: i32 = 4;

/// What a row does.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Shows the overview.
    Overview,
    /// Shows the AI agents page.
    Agents,
    /// Shows the connections page.
    Connections,
    /// Shows the saved credentials page.
    Credentials,
    /// Shows the alerts page.
    Alerts,
    /// Shows the Active jobs page.
    Jobs,
    /// Opens settings at a section.
    Settings(Section),
    /// Shows a resource.
    Resource(ResourceId),
    /// Runs one of the open resource's actions, through the confirmation when it is destructive.
    Action(ResourceId, ActionSpec),
    /// Refreshes now.
    Refresh,
    /// Collapses or opens the sidebar.
    Sidebar,
    /// Switches to a theme.
    Theme(ThemePreference),
    /// Checks for updates now.
    CheckUpdates,
}

/// One row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Its words.
    pub title: String,
    /// Quieter words after it, such as the resource's provider.
    pub hint: String,
    /// Its glyph.
    pub icon: Icon,
    /// The group it is listed under.
    pub group: &'static str,
    /// What Enter does.
    pub target: Target,
}

/// The palette while open.
pub struct Palette {
    /// The search field.
    pub input: Entity<TextInput>,
    /// The chosen row, among the matches.
    pub chosen: usize,
    /// Keeps the chosen row in view.
    pub scroll: ScrollHandle,
    _typing: Subscription,
}

impl Workspace {
    /// Opens the palette, focused, or closes it.
    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        let input = cx.new(|cx| TextInput::new(copy::PALETTE_PLACEHOLDER, false, cx));
        let typing = cx.observe(&input, |this, _, cx| {
            if let Some(palette) = this.palette.as_mut() {
                palette.chosen = 0;
                palette.scroll.scroll_to_item(0);
            }
            cx.notify();
        });
        let handle = input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        self.palette = Some(Palette { input, chosen: 0, scroll: ScrollHandle::new(), _typing: typing });
        cx.notify();
    }

    /// Closes the palette and gives the window its keys back.
    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// The rows matching what is typed, best first.
    pub fn palette_rows(&self, cx: &gpui::App) -> Vec<Row> {
        let query = self.palette.as_ref().map(|palette| palette.input.read(cx).text().to_owned()).unwrap_or_default();
        filter(self.every_row(), &query)
    }

    /// Moves the choice by `step` rows, wrapping.
    pub fn move_palette(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.palette_rows(cx).len();
        let Some(palette) = self.palette.as_mut() else { return };
        if count == 0 {
            return;
        }
        palette.chosen = palette.chosen.saturating_add_signed(step).min(count - 1);
        if step < 0 && palette.chosen == 0 && count > 1 {
            palette.scroll.scroll_to_item(0);
        }
        palette.scroll.scroll_to_item(palette.chosen);
        cx.notify();
    }

    /// Runs the chosen row, or row `index` when clicked.
    pub fn run_palette(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.palette_rows(cx);
        let Some(chosen) = index.or_else(|| self.palette.as_ref().map(|palette| palette.chosen)) else { return };
        let Some(row) = rows.into_iter().nth(chosen) else { return };
        self.close_palette(window, cx);
        match row.target {
            Target::Overview => self.select_overview(cx),
            Target::Agents => self.select_agents(cx),
            Target::Connections => self.select_connections(cx),
            Target::Credentials => self.select_credentials(cx),
            Target::Alerts => self.select_alerts(cx),
            Target::Jobs => self.select_jobs(cx),
            Target::Settings(section) => self.open_settings(section, cx),
            Target::Resource(id) => self.select(id, cx),
            Target::Action(id, spec) => self.request(id, spec, cx),
            Target::Refresh => self.refresh(cx),
            Target::Sidebar => self.toggle_sidebar(cx),
            Target::Theme(preference) => self.set_theme(preference, cx),
            Target::CheckUpdates => self.check_updates(true, cx),
        }
    }

    /// Every row before filtering: the open resource's actions, pages, resources, then commands.
    fn every_row(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if let (Selection::Resource(id), Actions::Ready(actions)) = (&self.selection, &self.actions) {
            let name = self.find(id).map(|(_, resource)| resource.name.clone()).unwrap_or_default();
            rows.extend(actions.iter().map(|spec| Row {
                title: spec.label.clone(),
                hint: name.clone(),
                icon: Icon::Action,
                group: copy::PALETTE_ACTIONS,
                target: Target::Action(id.clone(), spec.clone()),
            }));
        }
        let page = |title: &str, icon, target| Row { title: title.to_owned(), hint: String::new(), icon, group: copy::PALETTE_PAGES, target };
        rows.push(page(copy::OVERVIEW, Icon::Home, Target::Overview));
        rows.push(page(copy::AGENTS, Icon::Agent, Target::Agents));
        rows.push(page(copy::CONNECTIONS, Icon::Connection, Target::Connections));
        rows.push(page(copy::CREDENTIALS_PAGE, Icon::Key, Target::Credentials));
        rows.push(page(copy::ALERTS, Icon::Bell, Target::Alerts));
        rows.push(page(copy::JOBS, Icon::Runner, Target::Jobs));
        for provider in &self.snapshot.providers {
            rows.extend(provider.resources.iter().map(|resource| Row {
                title: resource.name.clone(),
                hint: format!("{}  {}", copy::resource_kind(resource.kind), provider.info.label),
                icon: kind_icon(resource.kind),
                group: copy::PALETTE_RESOURCES,
                target: Target::Resource(resource.id.clone()),
            }));
        }
        let command = |title: &str, icon, target| Row { title: title.to_owned(), hint: String::new(), icon, group: copy::PALETTE_COMMANDS, target };
        rows.push(command(copy::REFRESH, Icon::Refresh, Target::Refresh));
        rows.push(command(copy::PALETTE_SIDEBAR, Icon::Sidebar, Target::Sidebar));
        let other = if self.chrome.prefs.theme == ThemePreference::Dark { ThemePreference::Light } else { ThemePreference::Dark };
        rows.push(command(&copy::palette_theme(other), if other == ThemePreference::Dark { Icon::Moon } else { Icon::Sun }, Target::Theme(other)));
        rows.push(command(copy::PALETTE_CHECK_UPDATES, Icon::Update, Target::CheckUpdates));
        rows.push(command(copy::SETTINGS, Icon::Settings, Target::Settings(Section::General)));
        rows.push(command(copy::REVEAL_CODE, Icon::Approval, Target::Settings(Section::Security)));
        rows.push(command(copy::SECTION_NOTIFICATIONS, Icon::Bell, Target::Settings(Section::Notifications)));
        rows
    }
}

/// The rows matching `query`, best first; every row, in order, when it is empty.
fn filter(rows: Vec<Row>, query: &str) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return rows.into_iter().take(MAX_ROWS).collect();
    }
    let mut scored: Vec<(i32, usize, Row)> = rows
        .into_iter()
        .enumerate()
        .filter_map(|(order, row)| score(&query, &format!("{} {}", row.title, row.hint)).map(|points| (points, order, row)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(MAX_ROWS).map(|(_, _, row)| row).collect()
}

/// How well `query` matches `text` as a subsequence, or None when it does not: letters that start words or follow
/// the previous match score more, so `pve` finds "Proxmox VE" before "provider".
fn score(query: &str, text: &str) -> Option<i32> {
    let text = text.to_lowercase();
    let mut points = 0;
    let mut previous: Option<usize> = None;
    let mut letters = text.char_indices().peekable();
    let mut before = ' ';
    for wanted in query.chars().filter(|c| !c.is_whitespace()) {
        loop {
            let (index, letter) = letters.next()?;
            let starts_word = !before.is_alphanumeric();
            before = letter;
            if letter == wanted {
                points += 1;
                if starts_word {
                    points += WORD_START;
                }
                if previous.is_some_and(|last| last + 1 == index) {
                    points += RUN;
                }
                previous = Some(index);
                break;
            }
        }
    }
    Some(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_starts_win() {
        let initials = score("pve", "proxmox ve").unwrap_or_default();
        let inside = score("pve", "approve").unwrap_or_default();
        assert!(initials > inside, "{initials} > {inside}");
    }

    #[test]
    fn a_missing_letter_is_no_match() {
        assert_eq!(score("xyz", "proxmox"), None);
        assert!(score("nas", "Synology NAS").is_some());
    }
}
