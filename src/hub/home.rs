//! Home: the composer shown when no session is open, chats without a
//! project, the sidebar's brand and New Session button, and the first-run
//! onboarding (theme, account, first change). Every step can be skipped.

use super::*;
use gpui::svg;
use std::sync::Arc;

/// Where chats without a project live. pi needs a folder to run in.
pub(super) fn chats_directory() -> Option<PathBuf> {
    Some(sessions::app_data_directory()?.join("chats"))
}

/// Whether `path` is the folder for chats without a project.
pub(super) fn is_chats_directory(path: &Path) -> bool {
    let Some(chats) = chats_directory() else {
        return false;
    };
    let canonical = |path: &Path| path.canonicalize().map(crate::sessions::plain_path).unwrap_or_else(|_| path.to_path_buf());
    canonical(path) == canonical(&chats)
}

fn onboarding_marker() -> Option<PathBuf> {
    Some(sessions::app_data_directory()?.join("onboarded"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HomeMenu {
    Workspace,
    Environment,
    Model,
    Thinking,
    Help,
}

/// Help menu: (label, link). Support and docs live here, not in the frame.
const HELP_LINKS: [(&str, &str); 4] = [
    ("What's new", "https://github.com/pyoid/crust/commits/windows"),
    ("pi documentation", "https://github.com/earendil-works/pi"),
    ("Report a problem", "https://github.com/pyoid/crust/issues/new"),
    ("About Crust", "https://github.com/pyoid/crust"),
];

/// pi's thinking levels; `xhigh` and `max` only exist on some models.
const THINKING_LEVELS: [(&str, &str); 5] = [
    ("off", "Off"),
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OnboardingStep {
    Theme,
    Connect,
    Experience,
    Projects,
}

impl OnboardingStep {
    const ALL: [OnboardingStep; 4] = [Self::Theme, Self::Connect, Self::Experience, Self::Projects];

    fn index(self) -> usize {
        Self::ALL.iter().position(|step| *step == self).unwrap_or(0)
    }

    fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    fn previous(self) -> Option<Self> {
        self.index().checked_sub(1).map(|index| Self::ALL[index])
    }
}

pub(super) struct HomeState {
    pub(super) input: Entity<TextInput>,
    /// `None`: a chat without a project.
    pub(super) workspace: Option<PathBuf>,
    pub(super) model: Option<(String, String, String)>,
    /// `None`: the model's default.
    pub(super) thinking: Option<String>,
    pub(super) model_search: Entity<TextInput>,
    pub(super) focus_search: bool,
    pub(super) menu_scroll: gpui::ScrollHandle,
    pub(super) menu: Option<(HomeMenu, Point<Pixels>)>,
    pub(super) onboarding: Option<OnboardingStep>,
    /// Onboarding shows every theme, not just device, light and dark.
    pub(super) more_themes: bool,
    pub(super) onboarding_scroll: gpui::ScrollHandle,
    /// Folders found in pi's history for the last onboarding step; `None` while scanning.
    pub(super) past_projects: Option<Vec<sessions::PastProject>>,
    pub(super) picked_projects: HashSet<PathBuf>,
    _scan_task: Task<()>,
    /// A worktree for the next chat is being made; sending waits.
    pub(super) creating_worktree: bool,
    pub(super) focus: bool,
}

impl HomeState {
    pub(super) fn new(cx: &mut Context<HubView>) -> Self {
        let input = cx.new(|cx| TextInput::new("Describe what you want to build", cx));
        let model_search = cx.new(|cx| TextInput::single_line("Search models", cx));
        cx.observe(&model_search, |_, _, cx| cx.notify()).detach();
        Self {
            input,
            workspace: None,
            model: None,
            thinking: None,
            model_search,
            focus_search: false,
            menu_scroll: gpui::ScrollHandle::new(),
            menu: None,
            more_themes: false,
            onboarding_scroll: gpui::ScrollHandle::new(),
            past_projects: None,
            picked_projects: HashSet::new(),
            _scan_task: Task::ready(()),
            creating_worktree: false,
            onboarding: onboarding_marker()
                .is_some_and(|marker| !marker.exists())
                .then_some(OnboardingStep::Theme),
            focus: true,
        }
    }
}

impl HubView {
    /// The home composer: what New Session shows.
    pub(super) fn open_home(&mut self, cx: &mut Context<Self>) {
        self.active_chat = None;
        self.settings_page = None;
        self.providers_open = false;
        self.search_open = false;
        self.home.focus = true;
        cx.notify();
    }

    pub(super) fn send_home(&mut self, cx: &mut Context<Self>) {
        let text = self.home.input.read(cx).submit_text().trim().to_string();
        if text.is_empty() || self.home.creating_worktree {
            return;
        }
        if !matches!(self.installation, InstallationState::Ready(_)) {
            self.notice = Some(("pi is not ready yet.".to_string(), Color::Warning));
            cx.notify();
            return;
        }
        let workspace = match self.home.workspace.clone() {
            Some(workspace) => workspace,
            None => match chats_directory().filter(|dir| fs::create_dir_all(dir).is_ok()) {
                Some(dir) => dir,
                None => {
                    self.notice = Some((
                        "Could not create the folder for chats.".to_string(),
                        Color::Error,
                    ));
                    cx.notify();
                    return;
                }
            },
        };
        if self.home_uses_worktree(cx) {
            self.home.creating_worktree = true;
            self.notice = Some(("Creating a worktree for this chat…".to_string(), Color::Muted));
            let prompt = text.clone();
            let create = cx.background_spawn(async move { crate::worktree::create(&workspace, &prompt) });
            cx.spawn(async move |this, cx| {
                let created = create.await;
                this.update(cx, |this, cx| {
                    this.home.creating_worktree = false;
                    match created {
                        Ok(worktree) => {
                            this.notice = None;
                            this.start_home_chat(worktree, text, cx);
                        }
                        Err(error) => this.notice = Some((format!("Could not create the worktree: {error}"), Color::Error)),
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
            cx.notify();
            return;
        }
        self.start_home_chat(workspace, text, cx);
    }

    /// The environment chip says "New worktree" and the folder is a git project.
    fn home_uses_worktree(&self, cx: &App) -> bool {
        Settings::get(cx).new_chat_environment == "worktree"
            && self.home.workspace.as_deref().is_some_and(crate::worktree::in_repository)
    }

    fn start_home_chat(&mut self, workspace: PathBuf, text: String, cx: &mut Context<Self>) {
        // add_workspace keys entries by the canonical path; look the chat up the same way.
        let workspace = workspace.canonicalize().map(crate::sessions::plain_path).unwrap_or(workspace);
        self.add_workspace(workspace.clone(), cx);
        self.save(cx);
        let model = self
            .home
            .model
            .as_ref()
            .map(|(provider, id, _)| (provider.clone(), id.clone()));
        let thinking = self.home.thinking.clone();
        if let Some(chat) = self.start_chat_with(&workspace, None, true, cx) {
            chat.update(cx, |chat, cx| chat.send_initial(&text, model, thinking, cx));
        }
        self.home.input.update(cx, |input, cx| input.clear(cx));
        if self.home.onboarding.is_some() {
            self.finish_onboarding(cx);
        }
        cx.notify();
    }

    pub(super) fn start_onboarding(&mut self, cx: &mut Context<Self>) {
        self.home.onboarding = Some(OnboardingStep::Theme);
        self.open_home(cx);
    }

    fn go_to_step(&mut self, step: OnboardingStep, cx: &mut Context<Self>) {
        self.home.onboarding = Some(step);
        self.home.onboarding_scroll.set_offset(point(px(0.), px(0.)));
        let embedded = step == OnboardingStep::Connect;
        self.providers
            .update(cx, |providers, cx| providers.set_embedded(embedded, cx));
        if step == OnboardingStep::Projects && self.home.past_projects.is_none() {
            let scan = cx.background_spawn(async { sessions::past_projects(12) });
            self.home._scan_task = cx.spawn(async move |this, cx| {
                let found = scan.await;
                this.update(cx, |this, cx| {
                    let month_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 24 * 3600);
                    let found: Vec<_> = found
                        .into_iter()
                        .filter(|project| {
                            !is_chats_directory(&project.path)
                                && !this.workspaces.iter().any(|entry| sessions::same_directory(&project.path.to_string_lossy(), &entry.path))
                        })
                        .collect();
                    // Recent ones start ticked; the rest are a click away.
                    this.home.picked_projects = found
                        .iter()
                        .filter(|project| project.modified > month_ago)
                        .take(5)
                        .map(|project| project.path.clone())
                        .collect();
                    this.home.past_projects = Some(found);
                    cx.notify();
                })
                .ok();
            });
        }
        cx.notify();
    }

    pub(super) fn finish_onboarding(&mut self, cx: &mut Context<Self>) {
        // Projects ticked on the last step join the sidebar, most recent first.
        let picked: Vec<PathBuf> = self
            .home
            .past_projects
            .iter()
            .flatten()
            .filter(|project| self.home.picked_projects.contains(&project.path))
            .map(|project| project.path.clone())
            .collect();
        if let Some(first) = picked.first() {
            self.home.workspace = Some(first.canonicalize().map(sessions::plain_path).unwrap_or_else(|_| first.clone()));
        }
        for path in picked {
            self.add_workspace(path, cx);
        }
        self.home.picked_projects.clear();
        self.save(cx);
        self.home.onboarding = None;
        self.providers
            .update(cx, |providers, cx| providers.set_embedded(false, cx));
        if let Some(marker) = onboarding_marker() {
            if let Some(parent) = marker.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(marker, "");
        }
        self.home.focus = true;
        cx.notify();
    }

    // ---- Sidebar ----------------------------------------------------------

    /// One quiet sidebar row: icon and label, a soft fill when it is where you are.
    fn nav_row(
        &self,
        id: &'static str,
        icon: IconName,
        label: &'static str,
        keys: Option<&'static str>,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = cx.theme().colors.clone();
        h_flex()
            .id(id)
            .h(px(32.))
            .px(px(10.))
            .gap(px(10.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(selected, |this| this.bg(colors.ghost_element_selected))
            .when(!selected, |this| this.hover(|style| style.bg(colors.ghost_element_hover)))
            .child(Icon::new(icon).size(IconSize::Small).color(if selected {
                Color::Default
            } else {
                Color::Muted
            }))
            .child(div().flex_1().child(Label::new(label)))
            .children(keys.map(KeyHint::new))
    }

    pub(super) fn render_sidebar_top(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let home_open = self.active_chat.is_none()
            && self.settings_page.is_none()
            && !self.providers_open
            && !self.search_open;
        let showing_hidden = !self.show_hidden.is_empty();
        v_flex()
            .flex_none()
            .px(px(8.))
            .pt(px(8.))
            .gap(px(2.))
            .child(
                self.nav_row("new-session", IconName::Pencil, "New session", None, home_open, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.open_home(cx))),
            )
            .child(
                self.nav_row("nav-search", IconName::Search, "Search", Some("⌘K"), self.search_open, cx)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_palette(window, cx)
                    })),
            )
            .child(
                self.nav_row("nav-providers", IconName::Key, "Providers", None, self.providers_open, cx)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_providers(&OpenProviders, window, cx)
                    })),
            )
            .children(self.render_pinned(cx))
            // Section label, muted, with its two actions.
            .child(
                h_flex()
                    .h(px(28.))
                    .mt(px(16.))
                    .pl(px(10.))
                    .pr(px(2.))
                    .gap(px(2.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(colors.text_muted)
                            .child("Workspaces"),
                    )
                    .child(
                        IconButton::new("sidebar-filter", IconName::Sliders)
                            .size(ButtonSize::Compact)
                            .toggle_state(showing_hidden)
                            .tooltip(Tooltip::text(if showing_hidden {
                                "Hide archived sessions"
                            } else {
                                "Show archived sessions"
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.show_hidden.is_empty() {
                                    this.show_hidden =
                                        this.workspaces.iter().map(|entry| entry.path.clone()).collect();
                                } else {
                                    this.show_hidden.clear();
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        IconButton::new("sidebar-add-folder", IconName::FolderPlus)
                            .size(ButtonSize::Compact)
                            .tooltip(Tooltip::with_keys("Add a workspace folder", "⌘O"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.prompt_add_workspace(&AddWorkspace, window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_sidebar_help(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.home.menu.is_some_and(|(menu, _)| menu == HomeMenu::Help);
        IconButton::new("sidebar-help", IconName::Info)
            .size(ButtonSize::Medium)
            .toggle_state(open)
            .tooltip(Tooltip::text("Help"))
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                let position = event.position();
                this.home.menu = match this.home.menu {
                    Some((HomeMenu::Help, _)) => None,
                    // Opens upward from the footer, left-aligned with the sidebar.
                    _ => Some((HomeMenu::Help, point(px(12.), position.y - px(180.)))),
                };
                cx.notify();
            }))
            .into_any_element()
    }

    /// Everything that used to sit behind the title bar's ⋯: providers, the
    /// pi experience, updates, the welcome, about and quit.
    pub(super) fn render_sidebar_more(&self, cx: &mut Context<Self>) -> AnyElement {
        IconButton::new("sidebar-more", IconName::Ellipsis)
            .size(ButtonSize::Medium)
            .toggle_state(self.app_menu.is_some())
            .tooltip(Tooltip::text("More"))
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                let position = event.position();
                this.app_menu = match this.app_menu {
                    Some(_) => None,
                    // Opens upward, left-aligned with the row.
                    None => Some(point(px(12.), position.y - px(20.))),
                };
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn render_sidebar_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let version = match &self.installation {
            InstallationState::Ready(installation) => Some(installation.version),
            _ => None,
        };
        self.nav_row("sidebar-settings", IconName::Settings, "Settings", None, self.settings_page.is_some(), cx)
            .flex_1()
            .when_some(version, |this, version| {
                this.tooltip(Tooltip::text(format!("Settings · pi {version}")))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_settings(&OpenSettings, window, cx)
            }))
            .into_any_element()
    }

    // ---- Home composer ----------------------------------------------------

    pub(super) fn render_home(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let workspace_label: SharedString = match &self.home.workspace {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string())
                .into(),
            None => "No folder, just chat".into(),
        };
        // No choice made here: pi's own default, which is the last model used.
        let (model_label, model_logo): (SharedString, IconName) = match self.effective_home_model(cx) {
            Some((provider, _, name)) => (name.into(), crate::providers::provider_logo(&provider).unwrap_or(IconName::Bot)),
            None => ("Choose model".into(), IconName::Bot),
        };
        let has_text = !self.home.input.read(cx).text().trim().is_empty() && !self.home.creating_worktree;
        let in_repository = self.home.workspace.as_deref().is_some_and(crate::worktree::in_repository);
        let worktree = Settings::get(cx).new_chat_environment == "worktree";
        // Thinking only matters for models that reason (or the unknown default).
        let reasons = match &self.home.model {
            None => true,
            Some((provider, id, _)) => self
                .providers
                .read(cx)
                .models()
                .iter()
                .any(|model| model.provider == *provider && model.id == *id && model.reasoning),
        };
        let thinking_label: SharedString = match &self.home.thinking {
            Some(level) => {
                let label = THINKING_LEVELS
                    .iter()
                    .find(|(value, _)| value == level)
                    .map_or(level.as_str(), |(_, label)| label);
                format!("{label} thinking").into()
            }
            None => "Thinking".into(),
        };

        let chip = |id: &'static str, icon: IconName, label: SharedString, menu: HomeMenu, cx: &mut Context<Self>| {
            let open = self.home.menu.is_some_and(|(open, _)| open == menu);
            // The chat composer's quiet chip: muted icon and label, a fill on hover.
            h_flex()
                .id(id)
                .h(px(32.))
                .px(px(10.))
                .gap(px(6.))
                .rounded_full()
                .cursor_pointer()
                .when(open, |this| this.bg(colors.element_active))
                .hover(|style| style.bg(colors.element_hover))
                .child(Icon::new(icon).size(IconSize::XSmall).color(Color::Muted))
                .child(div().text_size(px(13.)).text_color(colors.text_muted).child(label))
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let position = event.position();
                    this.home.menu = match this.home.menu {
                        Some((open, _)) if open == menu => None,
                        _ => Some((menu, point(position.x - px(12.), position.y + px(16.)))),
                    };
                    if menu == HomeMenu::Model && this.home.menu.is_some() {
                        this.home.model_search.update(cx, |input, cx| input.clear(cx));
                        this.home.focus_search = true;
                    }
                    cx.notify();
                }))
        };

        let headline = h_flex()
            .justify_center()
            .gap(px(10.))
            .child(mark(32.))
            .child(
                div()
                    .text_size(px(28.))
                    .line_height(px(36.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("What are we baking?"),
            );

        let (send_background, send_icon) = if has_text {
            (colors.text_accent, colors.editor_background)
        } else {
            (colors.text.opacity(0.12), colors.text.opacity(0.38))
        };
        // Rounder than other cards on purpose: the composer is the app's front door.
        let card = v_flex()
            .w_full()
            .rounded(px(24.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.elevated_surface_background)
            .shadow_sm()
            .key_context("HomeComposer")
            .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| this.send_home(cx)))
            .child(
                div()
                    .px(px(24.))
                    .pt(px(20.))
                    .pb(px(10.))
                    .min_h(px(76.))
                    .text_size(px(15.))
                    .line_height(px(24.))
                    .child(self.home.input.clone()),
            )
            .child(
                h_flex()
                    .px(px(12.))
                    .pb(px(10.))
                    .gap(px(8.))
                    .child(chip(
                        "home-workspace",
                        IconName::Folder,
                        workspace_label,
                        HomeMenu::Workspace,
                        cx,
                    ))
                    .when(in_repository, |row| {
                        let (icon, label) = if worktree {
                            (IconName::GitBranch, "New worktree")
                        } else {
                            (IconName::Monitor, "Local")
                        };
                        row.child(chip("home-environment", icon, label.into(), HomeMenu::Environment, cx))
                    })
                    .child(div().flex_1())
                    .when(reasons, |row| {
                        row.child(chip("home-thinking", IconName::Lightbulb, thinking_label, HomeMenu::Thinking, cx))
                    })
                    .child(chip("home-model", model_logo, model_label, HomeMenu::Model, cx))
                    .child(
                        div()
                            .id("home-send")
                            .size(px(32.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(send_background)
                            .when(has_text, |this| this.cursor_pointer())
                            .child(
                                svg()
                                    .path(IconName::ArrowUp.path())
                                    .size(px(16.))
                                    .text_color(send_icon),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.send_home(cx))),
                    ),
            );

        let stack = v_flex()
            .w_full()
            .max_w(px(720.))
            .child(headline)
            .child(div().mt(px(32.)).child(card))
            .children(self.render_connect_hint(cx).map(|hint| div().mt(px(12.)).child(hint)))
            .children(self.render_recent(cx).map(|recent| div().mt(px(32.)).child(recent)));

        v_flex()
            .flex_1()
            .size_full()
            .items_center()
            .justify_center()
            .px(px(24.))
            .bg(colors.editor_background)
            .child(stack)
            .into_any_element()
    }

    /// The last few chats across projects, a click from picking up where you left off.
    fn render_recent(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = cx.theme().colors.clone();
        let mut recent: Vec<_> = self
            .workspaces
            .iter()
            .flat_map(|entry| entry.sessions.iter().map(move |summary| (entry, summary)))
            .filter(|(_, summary)| !self.hidden_sessions.contains(&summary.path))
            .collect();
        if recent.is_empty() {
            return None;
        }
        recent.sort_by(|a, b| b.1.modified.cmp(&a.1.modified));
        let rows = recent.into_iter().take(4).enumerate().map(|(index, (entry, summary))| {
            let open = entry
                .chats
                .iter()
                .find(|chat| chat.view.read(cx).session_file() == Some(summary.path.as_path()))
                .map(|chat| chat.view.clone());
            let workspace = entry.path.clone();
            let file = summary.path.clone();
            h_flex()
                .id(("home-recent", index))
                .h(px(36.))
                .px(px(12.))
                .gap(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|style| style.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |this, _, _, cx| match &open {
                    Some(view) => this.activate(view.clone(), cx),
                    None => this.open_session(&workspace, file.clone(), cx),
                }))
                .child(Icon::new(IconName::MessageSquare).size(IconSize::XSmall).color(Color::Muted))
                .child(div().flex_1().min_w(px(0.)).child(Label::new(summary.title.clone()).truncate()))
                .child(Label::new(entry.name.clone()).size(LabelSize::Small).color(Color::Muted))
                .child(
                    div().w(px(44.)).flex().justify_end().child(
                        Label::new(sessions::relative_age(summary.modified)).size(LabelSize::Small).color(Color::Placeholder),
                    ),
                )
        });
        Some(
            v_flex()
                .gap(px(2.))
                .child(
                    div()
                        .px(px(12.))
                        .pb(px(6.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text_muted)
                        .child("Pick up where you left off"),
                )
                .children(rows)
                .into_any_element(),
        )
    }

    /// A blocked action says why: with no provider connected, a line under the
    /// composer explains it and offers the way out (a standard button, since
    /// Send keeps the screen's one accent).
    fn render_connect_hint(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let providers = self.providers.read(cx);
        if providers.has_connection() || !providers.is_loaded() {
            return None;
        }
        Some(
            h_flex()
                .gap(px(8.))
                .px(px(4.))
                .child(Icon::new(IconName::Info).size(IconSize::Small).color(Color::Muted))
                .child(
                    Label::new("Connect a model provider to start a chat.")
                        .color(Color::Muted),
                )
                .child(
                    Button::new("home-connect", "Connect")
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_providers(&OpenProviders, window, cx)
                        })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_home_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (menu, position) = self.home.menu?;
        let colors = cx.theme().colors.clone();
        let item = |id: SharedString, icon: Option<IconName>, label: SharedString, selected: bool| {
            h_flex()
                .id(id)
                .h(px(32.))
                .px(px(12.))
                .gap(px(8.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(selected, |this| this.bg(colors.ghost_element_selected))
                .hover(|style| style.bg(colors.ghost_element_hover))
                .children(icon.map(|icon| Icon::new(icon).size(IconSize::Small).color(Color::Muted)))
                .child(Label::new(label).truncate())
        };
        let mut list = v_flex()
            .id("home-menu")
            .relative()
            .w(px(280.))
            .max_h(px(360.))
            .overflow_y_scroll()
            .track_scroll(&self.home.menu_scroll)
            .children(crate::ui::scrollbar(&self.home.menu_scroll, cx))
            .p(px(6.))
            .gap(px(2.))
            .rounded(px(12.))
            .bg(crate::ui::overlay_background(&colors))
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.home.menu = None;
                cx.notify();
            }));
        match menu {
            HomeMenu::Workspace => {
                list = list.child(
                    item(
                        "home-ws-none".into(),
                        Some(IconName::MessageSquare),
                        "No project, just chat".into(),
                        self.home.workspace.is_none(),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.home.workspace = None;
                        this.home.menu = None;
                        cx.notify();
                    })),
                );
                for entry in self
                    .workspaces
                    .iter()
                    .filter(|entry| !is_chats_directory(&entry.path))
                {
                    let path = entry.path.clone();
                    let selected = self.home.workspace.as_ref() == Some(&entry.path);
                    list = list.child(
                        item(
                            format!("home-ws-{}", entry.path.display()).into(),
                            Some(IconName::Folder),
                            entry.name.clone(),
                            selected,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.home.workspace = Some(path.clone());
                            this.home.menu = None;
                            cx.notify();
                        })),
                    );
                }
                list = list.child(
                    item(
                        "home-ws-open".into(),
                        Some(IconName::FolderPlus),
                        "Open a folder…".into(),
                        false,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.home.menu = None;
                        this.prompt_add_workspace(&AddWorkspace, window, cx);
                    })),
                );
            }
            HomeMenu::Environment => {
                let current = Settings::get(cx).new_chat_environment.clone();
                for (value, icon, label) in [
                    ("local", IconName::Monitor, "Local"),
                    ("worktree", IconName::GitBranch, "New worktree"),
                ] {
                    list = list.child(
                        item(format!("home-env-{value}").into(), Some(icon), label.into(), current == value)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.home.menu = None;
                                crate::settings::set(cx, "new_chat_environment", value.into());
                                cx.notify();
                            })),
                    );
                }
            }
            HomeMenu::Model => {
                let colors = cx.theme().colors.clone();
                list = list.child(
                    h_flex()
                        .h(px(32.))
                        .px(px(12.))
                        .mb(px(4.))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .bg(colors.element_background)
                        .key_context("HomeModelSearch")
                        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                            if let Some(model) = this.filtered_models(cx).into_iter().next() {
                                this.home.model = Some((model.provider, model.id, model.name));
                                this.home.menu = None;
                                cx.notify();
                            }
                        }))
                        .child(Icon::new(IconName::Search).size(IconSize::Small).color(Color::Muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .h(px(32.))
                                .flex()
                                .items_center()
                                .child(div().w_full().min_w(px(0.)).child(self.home.model_search.clone())),
                        ),
                );
                let last_used = self.last_used_model(cx);
                let providers = self.providers.read(cx);
                let mut last_provider = String::new();
                for model in self.filtered_models(cx) {
                    let crate::providers::PickerModel { provider, id, name, context, .. } = model;
                    if provider != last_provider {
                        last_provider = provider.clone();
                        list = list.child(
                            div().px(px(12.)).pt(px(8.)).pb(px(2.)).child(
                                Label::new(providers.provider_name_for(&provider))
                                    .size(LabelSize::Small)
                                    .color(Color::Muted),
                            ),
                        );
                    }
                    let selected = self
                        .home
                        .model
                        .as_ref()
                        .is_some_and(|(p, i, _)| *p == provider && *i == id)
                        || (self.home.model.is_none() && last_used.as_ref().is_some_and(|(p, i, _)| *p == provider && *i == id));
                    let choice = (provider.clone(), id.clone(), name.clone());
                    // Name on the left, context size in its own column on the right.
                    list = list.child(
                        item(format!("home-model-{provider}/{id}").into(), None, name.into(), selected)
                            .child(div().flex_1())
                            .children(context.map(|tokens| {
                                Label::new(crate::providers::format_context(tokens))
                                    .size(LabelSize::Small)
                                    .color(Color::Muted)
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.home.model = Some(choice.clone());
                                this.home.menu = None;
                                cx.notify();
                            })),
                    );
                }
                if providers.models().is_empty() {
                    list = list.child(
                        item(
                            "home-model-connect".into(),
                            Some(IconName::Key),
                            "Connect a provider…".into(),
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.home.menu = None;
                            this.open_providers(&OpenProviders, window, cx);
                        })),
                    );
                }
            }
            HomeMenu::Help => {
                for (label, url) in HELP_LINKS {
                    list = list.child(
                        item(format!("help-{label}").into(), None, label.into(), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.home.menu = None;
                                cx.open_url(url);
                                cx.notify();
                            })),
                    );
                }
            }
            HomeMenu::Thinking => {
                let default = std::iter::once((None, "Model default".to_string()));
                let levels = THINKING_LEVELS
                    .into_iter()
                    .map(|(value, label)| (Some(value.to_string()), label.to_string()));
                for (level, label) in default.chain(levels) {
                    let selected = self.home.thinking == level;
                    list = list.child(
                        item(format!("home-thinking-{label}").into(), None, label.into(), selected)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.home.thinking = level.clone();
                                this.home.menu = None;
                                cx.notify();
                            })),
                    );
                }
            }
        }
        Some(
            deferred(anchored().position(position).child(list))
                .with_priority(1)
                .into_any_element(),
        )
    }

    /// Models matching the picker's search, in pi's order.
    /// The model a new chat from home will use: the one picked here, else
    /// pi's default (pi saves the last model you chose as its default).
    pub(super) fn effective_home_model(&self, cx: &App) -> Option<(String, String, String)> {
        self.home.model.clone().or_else(|| self.last_used_model(cx))
    }

    /// The model picked most recently in Crust, else pi's saved default.
    fn last_used_model(&self, cx: &App) -> Option<(String, String, String)> {
        let saved = Settings::get(cx).last_model.clone();
        let (provider, id) = match saved.split_once('/') {
            Some((provider, id)) if !provider.is_empty() && !id.is_empty() => (provider.to_string(), id.to_string()),
            _ => {
                let agent_dir = std::env::var_os("PI_CODING_AGENT_DIR")
                    .map(PathBuf::from)
                    .or_else(|| sessions::home_directory().map(|home| home.join(".pi/agent")))?;
                let settings: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(agent_dir.join("settings.json")).ok()?).ok()?;
                (
                    settings["defaultProvider"].as_str()?.to_string(),
                    settings["defaultModel"].as_str()?.to_string(),
                )
            }
        };
        let name = self
            .providers
            .read(cx)
            .models()
            .iter()
            .find(|model| model.provider == provider && model.id == id)
            .map(|model| model.name.clone())
            .unwrap_or_else(|| id.clone());
        Some((provider, id, name))
    }

    fn filtered_models(&self, cx: &App) -> Vec<crate::providers::PickerModel> {
        let query = self.home.model_search.read(cx).text().trim().to_lowercase();
        let providers = self.providers.read(cx);
        providers
            .models()
            .iter()
            .filter(|model| {
                query.is_empty()
                    || model.name.to_lowercase().contains(&query)
                    || model.id.to_lowercase().contains(&query)
                    || providers.provider_name_for(&model.provider).to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }

    // ---- Onboarding --------------------------------------------------------

    pub(super) fn render_onboarding(&self, step: OnboardingStep, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        // The side panel is the app's base layer, like the sidebar, so it
        // belongs in every theme; gold marks progress.
        let panel = colors.title_bar_background;
        let cream = colors.text;
        let mist = colors.text_muted;
        let gold = colors.text_accent;
        let on_gold = colors.editor_background;
        let index = step.index();
        const STEPS: [(&str, &str); 4] = [
            ("Pick a look", "Light, dark or yours"),
            ("Connect pi", "Find pi, then sign in"),
            ("Pick your pi", "How much Crust adds"),
            ("Bring your projects", "Straight from pi's history"),
        ];

        let step_list = v_flex().gap(px(4.)).children(STEPS.iter().enumerate().map(|(position, (name, hint))| {
            let done = position < index;
            let current = position == index;
            let marker = div()
                .size(px(28.))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .map(|this| {
                    if done {
                        this.bg(gold).child(svg().path(IconName::Check.path()).size(px(14.)).text_color(on_gold))
                    } else if current {
                        this.border_2().border_color(gold).text_color(gold).child((position + 1).to_string())
                    } else {
                        this.border_1().border_color(mist.opacity(0.4)).text_color(mist).child((position + 1).to_string())
                    }
                });
            h_flex()
                .gap(px(12.))
                .py(px(8.))
                .child(marker)
                .child(
                    v_flex()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(if current { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(if current || done { cream } else { mist })
                                .child(*name),
                        )
                        .child(div().text_size(px(12.)).text_color(mist).child(*hint)),
                )
        }));

        let brand = v_flex()
            .flex_none()
            .w(px(320.))
            .h_full()
            .bg(panel)
            .px(px(40.))
            .pt(px(48.))
            .pb(px(32.))
            .gap(px(32.))
            .child(
                v_flex()
                    .gap(px(16.))
                    .child(mark(64.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .child(div().text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).text_color(cream).child("Crust"))
                            .child(div().text_size(px(15.)).text_color(mist).child("pi, fresh out of the oven.")),
                    ),
            )
            .child(step_list)
            .child(div().flex_1())
            .child(div().text_size(px(12.)).text_color(mist).child("Everything here can be changed later in Settings."));

        let (heading, subheading): (&str, &str) = match step {
            OnboardingStep::Theme => ("Make it yours", "Pick how Crust looks. Following your device is a safe bet, or pick a favourite."),
            OnboardingStep::Connect => ("Connect pi", "Crust runs the pi on this computer. Sign in with a subscription or paste an API key; pi keeps it, so the terminal gets it too."),
            OnboardingStep::Experience => ("Pick your pi", "How much Crust adds to pi. Switch any time, even just by asking pi."),
            OnboardingStep::Projects => ("Bring in your projects", "Folders you have already worked in with pi, found in its session history. Pick the ones to keep in the sidebar."),
        };
        let pi_ready = matches!(self.installation, InstallationState::Ready(_));

        let body: AnyElement = match step {
            OnboardingStep::Theme => {
                let current = Settings::get(cx).theme.clone();
                let quick = h_flex()
                    .gap(px(16.))
                    .children([
                        (settings::THEME_SYSTEM, "Device default", IconName::Monitor),
                        (settings::THEME_LIGHT, "Light", IconName::Sun),
                        (settings::THEME_DARK, "Dark", IconName::Moon),
                    ]
                    .into_iter()
                    .map(|(value, label, icon)| {
                        let preview = if value == settings::THEME_SYSTEM {
                            TilePreview::System
                        } else {
                            TilePreview::Colors(crate::ui::Theme::crust(value == settings::THEME_DARK).colors)
                        };
                        theme_tile(value.into(), label.into(), Some(icon), preview, current.as_str() == value, cx)
                    }));
                let more = self.home.more_themes;
                v_flex()
                    .gap(px(16.))
                    .when(!more, |this| this.child(quick))
                    .when(more, |this| {
                        this.child(h_flex().flex_wrap().gap(px(12.)).children(theme_gallery(cx)))
                    })
                    .child(
                        h_flex().child(
                            Button::new("onboarding-more-themes", if more { "Fewer themes" } else { "More themes" })
                                .style(ButtonStyle::Subtle)
                                .icon(if more { IconName::ChevronDown } else { IconName::ChevronRight })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.home.more_themes = !this.home.more_themes;
                                    cx.notify();
                                })),
                        ),
                    )
                    .into_any_element()
            }
            OnboardingStep::Experience => v_flex()
                .gap(px(24.))
                .child(self.render_experience_cards(cx))
                .child(
                    v_flex()
                        .gap(px(8.))
                        .child(Label::new("How much of each run to show").color(Color::Muted))
                        .child(self.render_verbosity_picker(cx)),
                )
                .into_any_element(),
            OnboardingStep::Connect => match &self.installation {
                InstallationState::Ready(installation) => v_flex()
                    .w_full()
                    .gap(px(12.))
                    .child(status_row(
                        Icon::new(IconName::Check).size(IconSize::Small).color(Color::Success).into_any_element(),
                        format!("pi {} is ready", installation.version),
                        sessions::display_path(&installation.executable),
                        cx,
                    ))
                    .child(div().w_full().flex().child(AnyView::from(self.providers.clone())))
                    .into_any_element(),
                InstallationState::Checking => status_row(
                    Spinner::new().size(IconSize::Small).into_any_element(),
                    "Looking for pi…".to_string(),
                    "Checking PATH and the usual install folders.".to_string(),
                    cx,
                ),
                InstallationState::Failed(error) => div().flex().child(self.render_pi_setup(error, cx)).into_any_element(),
            },
            OnboardingStep::Projects => self.render_past_projects(cx),
        };

        let connected = self.providers.read(cx).has_connection();
        let picked = self.home.picked_projects.len();
        let next_label: SharedString = match step {
            OnboardingStep::Connect if !pi_ready || !connected => "Skip for now".into(),
            OnboardingStep::Projects if picked == 1 => "Add 1 project and start".into(),
            OnboardingStep::Projects if picked > 1 => format!("Add {picked} projects and start").into(),
            OnboardingStep::Projects => "Start baking".into(),
            _ => "Continue".into(),
        };
        let next = step.next();
        let footer = h_flex()
            .px(px(48.))
            .py(px(24.))
            .gap(px(12.))
            .when_some(step.previous(), |this, previous| {
                this.child(
                    Button::new("onboarding-back", "Back")
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(move |this, _, _, cx| this.go_to_step(previous, cx))),
                )
            })
            .child(div().flex_1())
            .child(primary_button("onboarding-next", next_label, cx).on_click(cx.listener(move |this, _, _, cx| {
                match next {
                    Some(next) => this.go_to_step(next, cx),
                    None => this.finish_onboarding(cx),
                }
            })));


        let content = v_flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(colors.editor_background)
            .child(
                h_flex()
                    .px(px(32.))
                    .pt(px(20.))
                    .child(div().flex_1())
                    .child(
                        Button::new("onboarding-skip", "Skip setup")
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.home.picked_projects.clear();
                                this.finish_onboarding(cx)
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("onboarding-content")
                    .flex_1()
                    .min_h(px(0.))
                    .relative()
                    .overflow_y_scroll()
                    .track_scroll(&self.home.onboarding_scroll)
                    .children(crate::ui::scrollbar(&self.home.onboarding_scroll, cx))
                    // Padding lives on the inner column: on the scroll area
                    // itself it would add up after the scrollbar every frame.
                    .child(
                        v_flex()
                            .w_full()
                            .px(px(48.))
                            .pt(px(8.))
                            .pb(px(24.))
                            .gap(px(24.))
                            .child(
                                v_flex()
                                    .gap(px(6.))
                                    .max_w(px(760.))
                                    .child(title_text(heading))
                                    .child(Label::new(subheading).color(Color::Muted)),
                            )
                            .child(div().w_full().max_w(px(960.)).flex().flex_col().child(body)),
                    ),
            )
            .child(footer);

        h_flex().size_full().child(brand).child(content).into_any_element()
    }
}

impl HubView {
    /// The last onboarding step: folders from pi's history, tick to keep.
    fn render_past_projects(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let open_folder = h_flex().child(
            Button::new("onboarding-open-folder", "Open another folder…")
                .style(ButtonStyle::Subtle)
                .icon(IconName::FolderPlus)
                .on_click(cx.listener(|this, _, window, cx| this.prompt_add_workspace(&AddWorkspace, window, cx))),
        );
        let Some(projects) = &self.home.past_projects else {
            return status_row(
                Spinner::new().size(IconSize::Small).into_any_element(),
                "Looking through pi's history…".to_string(),
                "Only folders that still exist are listed.".to_string(),
                cx,
            );
        };
        if projects.is_empty() {
            return v_flex()
                .gap(px(12.))
                .child(Label::new("No past projects yet. Open a folder now, or just start chatting.").color(Color::Muted))
                .child(open_folder)
                .into_any_element();
        }
        let all = projects.iter().all(|project| self.home.picked_projects.contains(&project.path));
        let list = v_flex()
            .w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.elevated_surface_background)
            .overflow_hidden()
            .children(projects.iter().enumerate().map(|(index, project)| {
                let picked = self.home.picked_projects.contains(&project.path);
                let path = project.path.clone();
                let name = project
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| project.path.display().to_string());
                let detail = format!(
                    "{} · {} {} · {}",
                    sessions::display_path(&project.path),
                    project.sessions,
                    if project.sessions == 1 { "session" } else { "sessions" },
                    sessions::relative_age(project.modified),
                );
                h_flex()
                    .id(("past-project", index))
                    .w_full()
                    .px(px(16.))
                    .py(px(10.))
                    .gap(px(12.))
                    .cursor_pointer()
                    .when(index > 0, |this| this.border_t_1().border_color(colors.border_variant))
                    .hover(|style| style.bg(colors.ghost_element_hover))
                    .child(checkbox(picked, &colors))
                    .child(Icon::new(IconName::Folder).size(IconSize::Small).color(Color::Muted))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().w_full().child(Label::new(name).weight(FontWeight::MEDIUM).truncate()))
                            .child(div().w_full().child(Label::new(detail).size(LabelSize::Small).color(Color::Muted).truncate())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.home.picked_projects.remove(&path) {
                            this.home.picked_projects.insert(path.clone());
                        }
                        cx.notify();
                    }))
            }));
        let all_paths: Vec<PathBuf> = projects.iter().map(|project| project.path.clone()).collect();
        v_flex()
            .gap(px(12.))
            .child(
                h_flex()
                    .w_full()
                    .child(
                        Label::new(format!("{} found", projects.len()))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("onboarding-pick-all", if all { "Select none" } else { "Select all" })
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if all {
                                    this.home.picked_projects.clear();
                                } else {
                                    this.home.picked_projects.extend(all_paths.iter().cloned());
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(list)
            .child(open_folder)
            .into_any_element()
    }
}

/// A one-line status: an icon, what is true and a quieter detail.
fn status_row(icon: AnyElement, title: String, detail: String, cx: &App) -> AnyElement {
    let colors = &cx.theme().colors;
    h_flex()
        .w_full()
        .gap(px(12.))
        .px(px(16.))
        .py(px(12.))
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border_variant)
        .bg(colors.elevated_surface_background)
        .child(div().size(px(20.)).flex().items_center().justify_center().child(icon))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .child(Label::new(title).weight(FontWeight::MEDIUM))
                .child(div().w_full().child(Label::new(detail).size(LabelSize::Small).color(Color::Muted).truncate())),
        )
        .into_any_element()
}

fn checkbox(checked: bool, colors: &crate::ui::ThemeColors) -> impl IntoElement {
    div()
        .size(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .map(|this| {
            if checked {
                this.bg(colors.text_accent)
                    .child(svg().path(IconName::Check.path()).size(px(12.)).text_color(colors.editor_background))
            } else {
                this.border_1().border_color(colors.border)
            }
        })
}

/// `text` cut to `max` characters with an ellipsis; gpui's truncate needs a
/// fixed width these flexible cards do not have.
pub(super) fn shorten(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() { format!("{}…", head.trim_end()) } else { head }
}

/// The Crust logo (resources/crust-logo.svg), drawn as an image.
pub(crate) fn mark(size: f32) -> impl IntoElement {
    static LOGO: std::sync::OnceLock<Arc<gpui::Image>> = std::sync::OnceLock::new();
    let image = LOGO.get_or_init(|| {
        let svg = swap_red_blue(include_str!("../../resources/crust-logo.svg"));
        Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Svg, svg.into_bytes()))
    });
    gpui::img(image.clone()).size(px(size)).flex_none()
}

/// gpui 0.2.2 uploads SVG image pixels as BGRA, so every `#rrggbb` is written
/// as `#bbggrr` for the colours to come out right.
fn swap_red_blue(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = rest.find('#') {
        out.push_str(&rest[..at]);
        let hex = &rest[at + 1..];
        if hex.len() >= 6 && hex.as_bytes()[..6].iter().all(u8::is_ascii_hexdigit) {
            out.push('#');
            out.push_str(&hex[4..6]);
            out.push_str(&hex[2..4]);
            out.push_str(&hex[0..2]);
            rest = &hex[6..];
        } else {
            out.push('#');
            rest = hex;
        }
    }
    out.push_str(rest);
    out
}

fn title_text(text: &str) -> impl IntoElement {
    div()
        .text_size(px(28.))
        .line_height(px(36.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_string())
}

/// A pill button in the text color: the one action that moves you on.
pub(super) fn primary_button(id: &'static str, label: impl Into<SharedString>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let label = label.into();
    let colors = &cx.theme().colors;
    h_flex()
        .id(id)
        .h(px(40.))
        .min_w(px(120.))
        .px(px(20.))
        .justify_center()
        .rounded(px(8.))
        .bg(colors.text_accent)
        .text_color(colors.editor_background)
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(colors.text_accent.blend(colors.editor_background.opacity(0.12))))
        .child(label)
}

#[allow(clippy::large_enum_variant)] // built once per tile, never stored
pub(super) enum TilePreview {
    /// Light and dark, split on the diagonal.
    System,
    Colors(crate::ui::ThemeColors),
}

/// A theme choice with a small preview of the window in that theme.
pub(super) fn theme_tile(
    value: SharedString,
    label: SharedString,
    icon: Option<IconName>,
    preview: TilePreview,
    selected: bool,
    cx: &mut Context<HubView>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    // Every preview is one SVG drawn from the theme's colors, so Device
    // default is literally the Light and Dark previews with a real clip path.
    let svg_text = match &preview {
        TilePreview::System => preview_svg(
            &crate::ui::Theme::crust(false).colors,
            Some(&crate::ui::Theme::crust(true).colors),
        ),
        TilePreview::Colors(theme) => preview_svg(theme, None),
    };
    let image = Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Svg,
        svg_text.into_bytes(),
    ));
    let picture = div()
        .w(px(182.))
        .h(px(104.))
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border_variant)
        .child(gpui::img(image).size_full());
    let setting = value.to_string();
    v_flex()
        .id(ElementId::Name(format!("theme-tile:{value}").into()))
        .w(px(198.))
        .p(px(6.))
        .gap(px(8.))
        .rounded(px(8.))
        .border_2()
        .border_color(if selected {
            colors.text_accent
        } else {
            gpui::transparent_black()
        })
        .cursor_pointer()
        .hover(|style| style.bg(colors.ghost_element_hover))
        .child(picture)
        .child(
            h_flex()
                .gap(px(6.))
                .px(px(4.))
                .pb(px(2.))
                .children(icon.map(|icon| {
                    Icon::new(icon).size(IconSize::Small).color(if selected {
                        Color::Accent
                    } else {
                        Color::Muted
                    })
                }))
                .child(Label::new(label).weight(FontWeight::MEDIUM).truncate())
                .child(div().flex_1())
                .children(selected.then(|| {
                    Icon::new(IconName::Check)
                        .size(IconSize::Small)
                        .color(Color::Accent)
                })),
        )
        .on_click(move |_, _, cx| settings::set(cx, "theme", json!(setting)))
        .into_any_element()
}


/// Preview size in points; the SVG is declared 4x larger so gpui, which
/// rasterizes SVG images at their declared size, draws it crisp when scaled.
const PREVIEW_W: f32 = 180.;
const PREVIEW_H: f32 = 102.;

fn svg_color(color: gpui::Hsla) -> String {
    let rgba = gpui::Rgba::from(color);
    let byte = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    // gpui 0.2.2 uploads SVG image pixels as BGRA: red and blue go in swapped.
    format!(
        "fill=\"#{:02x}{:02x}{:02x}\" fill-opacity=\"{:.3}\"",
        byte(rgba.b),
        byte(rgba.g),
        byte(rgba.r),
        rgba.a
    )
}

/// The miniature window: sidebar, a heading line and the composer pill.
fn preview_body(theme: &crate::ui::ThemeColors) -> String {
    let (w, h) = (PREVIEW_W, PREVIEW_H);
    let sidebar = 44.;
    let center = sidebar + (w - sidebar) / 2.;
    let top = (h - 25.) / 2.;
    format!(
        concat!(
            "<rect width=\"{w}\" height=\"{h}\" {bg}/>",
            "<rect width=\"{sb}\" height=\"{h}\" {panel}/>",
            "<rect x=\"{sb}\" width=\"1\" height=\"{h}\" {divider}/>",
            "<rect x=\"6\" y=\"6\" width=\"32\" height=\"8\" rx=\"3\" {block}/>",
            "<rect x=\"6\" y=\"18\" width=\"28\" height=\"4\" rx=\"2\" {line}/>",
            "<rect x=\"6\" y=\"26\" width=\"22\" height=\"4\" rx=\"2\" {accent_soft}/>",
            "<rect x=\"{lx}\" y=\"{ly}\" width=\"40\" height=\"4\" rx=\"2\" {heading}/>",
            "<rect x=\"{px}\" y=\"{py}\" width=\"63\" height=\"15\" rx=\"6\" {pill} stroke=\"{stroke}\" stroke-opacity=\"{stroke_a:.3}\" stroke-width=\"1\"/>",
            "<circle cx=\"{dx}\" cy=\"{dy}\" r=\"5\" {accent}/>",
        ),
        w = w,
        h = h,
        sb = sidebar,
        bg = svg_color(theme.editor_background),
        panel = svg_color(theme.panel_background),
        divider = svg_color(theme.border_variant),
        block = svg_color(theme.border),
        line = svg_color(theme.border_variant),
        accent_soft = svg_color(theme.text_accent.opacity(0.6)),
        lx = center - 20.,
        ly = top,
        heading = svg_color(theme.text_placeholder),
        px = center - 32. + 0.5,
        py = top + 9.5,
        pill = svg_color(theme.elevated_surface_background),
        stroke = {
            let rgba = gpui::Rgba::from(theme.border);
            let byte = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
            format!("#{:02x}{:02x}{:02x}", byte(rgba.b), byte(rgba.g), byte(rgba.r))
        },
        stroke_a = gpui::Rgba::from(theme.border).a,
        dx = center + 32. - 7.,
        dy = top + 17.,
        accent = svg_color(theme.text_accent),
    )
}

/// One theme's preview, or two split by a "/" when `dark` is given.
fn preview_svg(light: &crate::ui::ThemeColors, dark: Option<&crate::ui::ThemeColors>) -> String {
    let (w, h) = (PREVIEW_W, PREVIEW_H);
    let mut body = format!("<g clip-path=\"url(#round)\">{}", preview_body(light));
    if let Some(dark) = dark {
        body.push_str(&format!(
            "<g clip-path=\"url(#half)\">{}</g><line x1=\"0\" y1=\"{h}\" x2=\"{w}\" y2=\"0\" stroke=\"#8a8f98\" stroke-opacity=\"0.6\" stroke-width=\"1\"/>",
            preview_body(dark)
        ));
    }
    body.push_str("</g>");
    format!(
        concat!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sw}\" height=\"{sh}\" viewBox=\"0 0 {w} {h}\">",
            "<defs><clipPath id=\"round\"><rect width=\"{w}\" height=\"{h}\" rx=\"3\"/></clipPath>",
            "<clipPath id=\"half\"><polygon points=\"{w},0 {w},{h} 0,{h}\"/></clipPath></defs>",
            "{body}</svg>"
        ),
        sw = w * 4.,
        sh = h * 4.,
        w = w,
        h = h,
        body = body,
    )
}

/// Built-in and user themes as tiles, for Settings.
pub(super) fn theme_gallery(cx: &mut Context<HubView>) -> Vec<AnyElement> {
    let current = Settings::get(cx).theme.clone();
    let is = |name: &str| current.eq_ignore_ascii_case(name);
    let mut tiles = vec![
        theme_tile(settings::THEME_SYSTEM.into(), "Device default".into(), Some(IconName::Monitor), TilePreview::System, is(settings::THEME_SYSTEM), cx),
        theme_tile(settings::THEME_LIGHT.into(), "Light".into(), Some(IconName::Sun), TilePreview::Colors(crate::ui::Theme::crust(false).colors), is(settings::THEME_LIGHT), cx),
        theme_tile(settings::THEME_DARK.into(), "Dark".into(), Some(IconName::Moon), TilePreview::Colors(crate::ui::Theme::crust(true).colors), is(settings::THEME_DARK), cx),
        theme_tile("Ayu Light".into(), "Ayu Light".into(), None, TilePreview::Colors(crate::ui::Theme::ayu(false).colors), is("Ayu Light"), cx),
        theme_tile("Ayu Dark".into(), "Ayu Dark".into(), None, TilePreview::Colors(crate::ui::Theme::ayu(true).colors), is("Ayu Dark"), cx),
    ];
    // A file that shadows a built-in theme shows once, as the user's.
    let mut seen = std::collections::HashSet::new();
    let themes: Vec<(SharedString, crate::ui::ThemeColors, bool)> = cx
        .global::<settings::UserThemes>()
        .themes
        .iter()
        .filter(|theme| seen.insert(theme.name.to_lowercase()))
        .map(|theme| (theme.name.clone(), theme.theme().colors, theme.is_bundled()))
        .collect();
    for (name, colors, bundled) in themes {
        let selected = is(&name);
        let icon = (!bundled).then_some(IconName::Sparkle);
        tiles.push(theme_tile(name.clone(), name, icon, TilePreview::Colors(colors), selected, cx));
    }
    tiles
}

#[cfg(test)]
mod tests {
    #[test]
    fn logo_colours_swap_red_and_blue() {
        assert_eq!(super::swap_red_blue(r##"fill="#1f3a4d" x="#zz""##), r##"fill="#4d3a1f" x="#zz""##);
    }

    use super::*;

    #[test]
    fn long_titles_are_shortened() {
        assert_eq!(shorten("short", 10), "short");
        assert_eq!(shorten("a much longer title", 6), "a much…");
    }

    #[test]
    fn previews_are_valid_svg() {
        let light = crate::ui::Theme::crust(false).colors;
        let dark = crate::ui::Theme::crust(true).colors;
        for text in [preview_svg(&light, None), preview_svg(&light, Some(&dark))] {
            assert!(text.starts_with("<svg") && text.ends_with("</svg>"));
            assert_eq!(text.matches("<g").count(), text.matches("</g>").count());
        }
    }

    #[test]
    fn chats_directory_is_recognised_however_it_is_spelled() {
        let Some(dir) = chats_directory() else {
            return;
        };
        assert!(is_chats_directory(&dir));
        assert!(!is_chats_directory(Path::new("/definitely/not/chats")));
    }
}
