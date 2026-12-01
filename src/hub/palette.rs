//! The Ctrl+K palette: one box that finds anything in the app. Sessions,
//! workspaces, actions, settings and themes, with "Search in messages" as the
//! way into full-text search. It drops down from the title bar's search field.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Entity, Focusable, KeyDownEvent, ScrollHandle, SharedString,
    Subscription, Window, anchored, deferred, div, point, px,
};
use serde_json::json;

use super::{HubView, OpenProviders, OpenSettings, SearchSessions, home};
use crate::settings::{self, Settings};
use crate::text_input::TextInput;
use crate::ui::prelude::*;

pub(super) const PALETTE_WIDTH: f32 = 600.;
const MAX_RESULTS: usize = 60;

pub(super) struct Palette {
    input: Entity<TextInput>,
    selected: usize,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

#[derive(Clone)]
enum Target {
    Session { workspace: PathBuf, file: PathBuf },
    Workspace(PathBuf),
    NewSession,
    OpenFolder,
    Settings,
    Providers,
    Experience,
    SearchMessages(String),
    Theme(String),
    ToggleDetails,
    SessionTree,
    FindInChat,
    ReloadSessions,
    Compact,
    Verbosity(&'static str),
    SetExperience(&'static str),
    Permission(&'static str),
    ToggleTerminal,
    NewTerminal,
    ExternalTerminal,
    Shortcuts,
    RunScript(String),
}

#[derive(Clone)]
struct Item {
    section: &'static str,
    icon: IconName,
    label: SharedString,
    detail: SharedString,
    keys: Option<&'static str>,
    target: Target,
}

/// Case-insensitive: every word of the query appears in the label or detail.
fn matches(query: &str, item: &Item) -> bool {
    let haystack = format!("{} {} {}", item.label, item.detail, item.section).to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(&word.to_lowercase()))
}

impl HubView {
    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_none() {
            self.refresh_scripts(cx);
            let input = cx.new(|cx| TextInput::single_line("Search sessions, settings, themes, actions…", cx));
            let subscription = cx.observe(&input, |this, _, cx| {
                if let Some(palette) = &mut this.palette {
                    palette.selected = 0;
                    palette.scroll.set_offset(gpui::point(px(0.), px(0.)));
                }
                cx.notify();
            });
            self.palette = Some(Palette {
                input,
                selected: 0,
                scroll: ScrollHandle::new(),
                _subscription: subscription,
            });
        }
        if let Some(palette) = &self.palette {
            window.focus(&palette.input.read(cx).focus_handle(cx));
        }
        cx.notify();
    }

    pub(super) fn close_palette(&mut self, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            self.focus_active_chat = true;
            cx.notify();
        }
    }

    fn palette_items(&self, query: &str, cx: &mut Context<Self>) -> Vec<Item> {
        let action = |icon, label: &str, detail: &str, keys, target| Item {
            section: "Actions",
            icon,
            label: label.to_string().into(),
            detail: detail.to_string().into(),
            keys,
            target,
        };
        let mut items = vec![
            action(IconName::Pencil, "New session", "Start a new chat", Some("⌘N"), Target::NewSession),
            action(IconName::FolderPlus, "Open a folder", "Add a workspace", Some("⌘O"), Target::OpenFolder),
            action(IconName::Settings, "Settings", "Theme, fonts, plugins", Some("⌘,"), Target::Settings),
            action(IconName::Key, "Providers", "Accounts, API keys and usage", None, Target::Providers),
            action(IconName::Layers, "Pi experience", "Classic, Everyday or Agentic pi, and verbosity", None, Target::Experience),
            action(IconName::Keyboard, "Keyboard shortcuts", "Every shortcut, by area", Some("⌘/"), Target::Shortcuts),
        ];
        if self.active_chat.is_some() {
            items.push(action(IconName::Search, "Find in chat", "Search this session's messages", Some("⌘F"), Target::FindInChat));
            items.push(action(IconName::ListTree, "Session tree", "Branches of this session", Some("⌘⇧T"), Target::SessionTree));
            items.push(action(IconName::Eye, "Expand or collapse step details", "Thinking and tool output", Some("⌘⇧E"), Target::ToggleDetails));
            items.push(action(IconName::Compact, "Compact context", "Summarize older messages to free up room", Some("⌘⇧C"), Target::Compact));
            items.push(action(IconName::Terminal, "Toggle terminal", "Show or hide the terminal below the chat", Some("⌘J"), Target::ToggleTerminal));
            items.push(action(IconName::Terminal, "New terminal", "Another shell in this project", Some("⌃⇧`"), Target::NewTerminal));
            items.push(action(IconName::Terminal, "Open external terminal", "This project in your own terminal app", None, Target::ExternalTerminal));
            // Once you type ("run"), so the empty list stays short.
            items.extend(self.active_scripts(cx).iter().filter(|_| !query.is_empty()).map(|script| Item {
                section: "Run",
                icon: IconName::Play,
                label: format!("Run {}", script.name).into(),
                detail: script.command.clone().into(),
                keys: None,
                target: Target::RunScript(script.command.clone()),
            }));
        }
        // Settings choices show once you type, so the empty list stays short.
        let settings_choices = !query.is_empty();
        for (value, label) in [("classic", "Classic pi"), ("everyday", "Everyday pi"), ("agentic", "Agentic pi")] {
            if settings_choices { items.push(Item { section: "Pi experience", icon: IconName::Layers, label: label.into(), detail: "Experience".into(), keys: None, target: Target::SetExperience(value) }); }
        }
        for (value, label) in [("everything", "Show everything"), ("balanced", "Balanced"), ("essentials", "Just the essentials")] {
            if settings_choices { items.push(Item { section: "Verbosity", icon: IconName::Eye, label: label.into(), detail: "How much of a run the chat shows".into(), keys: None, target: Target::Verbosity(value) }); }
        }
        for (value, label) in [("ask", "Ask before changes"), ("edits", "Accept edits"), ("auto", "Auto"), ("plan", "Plan mode"), ("full", "Full access")] {
            if settings_choices { items.push(Item { section: "Permissions", icon: IconName::ShieldCheck, label: label.into(), detail: "Permission mode".into(), keys: None, target: Target::Permission(value) }); }
        }
        if self.workspaces.iter().any(|entry| !entry.chats.is_empty()) {
            items.push(action(IconName::Refresh, "Reload open sessions", "Restart their pi processes", Some("⌘⇧R"), Target::ReloadSessions));
        }

        // Sessions, most recent first across every workspace.
        let mut sessions: Vec<(&super::WorkspaceEntry, &crate::sessions::SessionSummary)> = self
            .workspaces
            .iter()
            .flat_map(|entry| entry.sessions.iter().map(move |session| (entry, session)))
            .collect();
        sessions.sort_by(|a, b| b.1.modified.cmp(&a.1.modified));
        let session_limit = if query.is_empty() { 6 } else { usize::MAX };
        items.extend(sessions.into_iter().take(session_limit).map(|(entry, session)| Item {
            section: "Sessions",
            icon: IconName::MessageSquare,
            label: home::shorten(&session.title, 80).into(),
            detail: entry.name.clone(),
            keys: None,
            target: Target::Session {
                workspace: entry.path.clone(),
                file: session.path.clone(),
            },
        }));

        if !query.is_empty() {
            items.extend(self.workspaces.iter().map(|entry| Item {
                section: "Workspaces",
                icon: IconName::Folder,
                label: entry.name.clone(),
                detail: crate::sessions::display_path(&entry.path).into(),
                keys: None,
                target: Target::Workspace(entry.path.clone()),
            }));
            let current = Settings::get(cx).theme.clone();
            let mut names: Vec<(String, String)> = vec![
                (settings::THEME_SYSTEM.into(), "Device default".into()),
                (settings::THEME_LIGHT.into(), "Light".into()),
                (settings::THEME_DARK.into(), "Dark".into()),
            ];
            let mut seen = std::collections::HashSet::new();
            for theme in &cx.global::<settings::UserThemes>().themes {
                if seen.insert(theme.name.to_lowercase()) {
                    names.push((theme.name.to_string(), theme.name.to_string()));
                }
            }
            items.extend(names.into_iter().map(|(value, label)| Item {
                section: "Themes",
                icon: IconName::Sun,
                detail: if current.eq_ignore_ascii_case(&value) { "Current theme".into() } else { "Theme".into() },
                label: label.into(),
                keys: None,
                target: Target::Theme(value),
            }));
        }

        let mut found: Vec<Item> = items.into_iter().filter(|item| matches(query, item)).take(MAX_RESULTS).collect();
        // One heading per section, in a fixed order (the sort is stable).
        const ORDER: [&str; 8] = ["Actions", "Run", "Sessions", "Workspaces", "Pi experience", "Verbosity", "Permissions", "Themes"];
        found.sort_by_key(|item| ORDER.iter().position(|section| *section == item.section).unwrap_or(ORDER.len()));
        if !query.is_empty() {
            found.push(Item {
                section: "Messages",
                icon: IconName::Search,
                label: format!("Search messages for \u{201c}{query}\u{201d}").into(),
                detail: "Every session, full text".into(),
                keys: Some("⌘⇧F"),
                target: Target::SearchMessages(query.to_string()),
            });
        }
        found
    }

    fn run_palette_item(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(cx);
        match target {
            Target::Session { workspace, file } => self.open_session(&workspace, file, cx),
            Target::Workspace(path) => {
                if let Some(entry) = self.workspaces.iter_mut().find(|entry| entry.path == path) {
                    entry.expanded = true;
                }
                self.home.workspace = Some(path);
                self.open_home(cx);
            }
            Target::NewSession => self.open_home(cx),
            Target::OpenFolder => self.prompt_add_workspace(&super::AddWorkspace, window, cx),
            Target::Settings => self.open_settings(&OpenSettings, window, cx),
            Target::Providers => self.open_providers(&OpenProviders, window, cx),
            // Pi experience is the top section of Settings.
            Target::Experience => self.open_settings(&OpenSettings, window, cx),
            Target::SearchMessages(query) => {
                self.open_session_search(&SearchSessions, window, cx);
                self.set_search_text(query, cx);
            }
            Target::Theme(name) => settings::set(cx, "theme", json!(name)),
            Target::ToggleDetails => self.toggle_details(&super::ToggleDetails, window, cx),
            Target::SessionTree => {
                if let Some(chat) = self.active_chat.clone() {
                    chat.update(cx, |chat, cx| chat.toggle_tree(window, cx));
                }
            }
            Target::FindInChat => {
                if let Some(chat) = self.active_chat.clone() {
                    chat.update(cx, |chat, cx| chat.open_find(&crate::chat::FindInChat, window, cx));
                }
            }
            Target::ReloadSessions => self.reload_sessions(&super::ReloadSessions, window, cx),
            Target::Compact => {
                if let Some(chat) = self.active_chat.clone() {
                    chat.update(cx, |chat, cx| chat.compact(&crate::chat::Compact, window, cx));
                }
            }
            Target::ToggleTerminal => self.toggle_terminal(&super::ToggleTerminal, window, cx),
            Target::NewTerminal => self.new_terminal(&super::NewTerminal, window, cx),
            Target::ExternalTerminal => {
                if let Some(chat) = &self.active_chat {
                    crate::platform::open_terminal(chat.read(cx).workspace());
                }
            }
            Target::Shortcuts => self.toggle_shortcuts(window, cx),
            Target::RunScript(command) => self.run_script(&command, window, cx),
            Target::Verbosity(value) => settings::set(cx, "verbosity", json!(value)),
            Target::SetExperience(value) => settings::set(cx, "pi_experience", json!(value)),
            Target::Permission(value) => settings::set(cx, "permission_mode", json!(value)),
        }
        cx.notify();
    }

    fn on_palette_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = &self.palette else { return };
        let query = palette.input.read(cx).text().trim().to_string();
        let sections: Vec<&'static str> = self.palette_items(&query, cx).iter().map(|item| item.section).collect();
        let count = sections.len();
        let palette = self.palette.as_mut().expect("checked above");
        match event.keystroke.key.as_str() {
            "escape" => self.close_palette(cx),
            "down" if count > 0 => {
                palette.selected = (palette.selected + 1) % count;
                palette.scroll.scroll_to_item(child_index(&sections, palette.selected));
            }
            "up" if count > 0 => {
                palette.selected = (palette.selected + count - 1) % count;
                palette.scroll.scroll_to_item(child_index(&sections, palette.selected));
            }
            "enter" => {
                let selected = palette.selected;
                if let Some(item) = self.palette_items(&query, cx).into_iter().nth(selected) {
                    self.run_palette_item(item.target, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn render_palette(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let palette = self.palette.as_ref()?;
        let colors = cx.theme().colors.clone();
        let input = palette.input.clone();
        let scroll = palette.scroll.clone();
        let selected = palette.selected;
        let query = input.read(cx).text().trim().to_string();
        let items = self.palette_items(&query, cx);

        let mut list: Vec<AnyElement> = Vec::new();
        let mut last_section = "";
        for (index, item) in items.into_iter().enumerate() {
            if item.section != last_section {
                last_section = item.section;
                list.push(
                    div()
                        .px(px(10.))
                        .pt(px(if index == 0 { 4. } else { 10. }))
                        .pb(px(4.))
                        .child(Label::new(item.section).size(LabelSize::Small).color(Color::Muted))
                        .into_any_element(),
                );
            }
            let is_selected = index == selected;
            let target = item.target.clone();
            list.push(
                h_flex()
                    .id(("palette-item", index))
                    .h(px(36.))
                    .px(px(10.))
                    .gap(px(10.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(is_selected, |this| this.bg(colors.element_active))
                    .when(!is_selected, |this| this.hover(|style| style.bg(colors.ghost_element_hover)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run_palette_item(target.clone(), window, cx)
                    }))
                    .child(Icon::new(item.icon).size(IconSize::Small).color(if is_selected {
                        Color::Default
                    } else {
                        Color::Muted
                    }))
                    .child(div().flex_none().max_w(px(340.)).child(Label::new(item.label)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(Label::new(home::shorten(&item.detail, 48)).color(Color::Muted)),
                    )
                    .children(item.keys.map(KeyHint::new))
                    .into_any_element(),
            );
        }

        let viewport = window.viewport_size();
        let width = px(PALETTE_WIDTH).min(viewport.width - px(32.));
        let left = (viewport.width - width) / 2.;
        Some(
            deferred(
                anchored().position(point(left, px(6.))).child(
                    v_flex()
                        .id("palette")
                        .w(width)
                        .max_h(viewport.height * 0.7)
                        .rounded(px(12.))
                        .bg(crate::ui::overlay_background(&colors))
                        .shadow_lg()
                        .occlude()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_palette(cx)))
                        .capture_key_down(cx.listener(Self::on_palette_key))
                        .child(
                            h_flex()
                                .h(px(48.))
                                .px(px(14.))
                                .gap(px(10.))
                                .border_b_1()
                                .border_color(colors.border_variant)
                                .child(Icon::new(IconName::Search).size(IconSize::Medium).color(Color::Muted))
                                .child(div().flex_1().child(input))
                                .child(KeyHint::new("Esc")),
                        )
                        .child(
                            div()
                                .id("palette-scroll")
                                .relative()
                                .flex_1()
                                .min_h(px(0.))
                                .overflow_y_scroll()
                                .track_scroll(&scroll)
                                .p(px(6.))
                                .children(list)
                                .children(crate::ui::scrollbar(&scroll, cx)),
                        ),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_query_word_must_match() {
        let item = Item {
            section: "Themes",
            icon: IconName::Sun,
            label: "Ayu Dark".into(),
            detail: "Theme".into(),
            keys: None,
            target: Target::NewSession,
        };
        assert!(matches("ayu", &item));
        assert!(matches("dark theme", &item));
        assert!(matches("themes", &item));
        assert!(!matches("ayu light", &item));
    }
}

/// Where row `index` sits among the scroll area's children: rows plus a
/// heading before each new section.
fn child_index(sections: &[&str], index: usize) -> usize {
    let mut headings = 0;
    let mut last = "";
    for section in sections.iter().take(index + 1) {
        if *section != last {
            headings += 1;
            last = section;
        }
    }
    index + headings
}

#[cfg(test)]
mod child_index_tests {
    #[test]
    fn headings_shift_rows() {
        let sections = ["Actions", "Actions", "Themes", "Themes"];
        assert_eq!(super::child_index(&sections, 0), 1);
        assert_eq!(super::child_index(&sections, 1), 2);
        assert_eq!(super::child_index(&sections, 2), 4);
        assert_eq!(super::child_index(&sections, 3), 5);
    }
}
