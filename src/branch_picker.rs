//! The branch name in the Changes panel and the Overview: a click opens a
//! searchable list of local branches, most recently committed first, to
//! switch to one or create a new one from the search text.

use std::path::{Path, PathBuf};

use gpui::{AnyElement, Context, Corner, ElementId, Entity, EventEmitter, Focusable, FontWeight, Task, Window, anchored, deferred, div, px};

use crate::diff::git;
use crate::text_input::TextInput;
use crate::ui::prelude::*;

/// The branch changed; the panels should read git again.
pub struct BranchSwitched;

pub struct BranchPicker {
    root: Option<PathBuf>,
    /// `None` on a detached HEAD.
    current: Option<String>,
    open: bool,
    search: Entity<TextInput>,
    branches: Vec<String>,
    busy: bool,
    error: Option<String>,
    _task: Task<()>,
}

impl EventEmitter<BranchSwitched> for BranchPicker {}

impl BranchPicker {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::single_line("Search or create a branch", cx));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        Self {
            root: None,
            current: None,
            open: false,
            search,
            branches: Vec::new(),
            busy: false,
            error: None,
            _task: Task::ready(()),
        }
    }

    /// Follows the Changes panel's repository and branch.
    pub fn set(&mut self, root: Option<PathBuf>, current: Option<String>, cx: &mut Context<Self>) {
        if self.root != root {
            self.open = false;
        }
        if self.root != root || self.current != current {
            self.root = root;
            self.current = current;
            cx.notify();
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        self.open = !self.open;
        self.error = None;
        if self.open {
            self.search.update(cx, |input, cx| input.clear(cx));
            window.focus(&self.search.read(cx).focus_handle(cx));
            let load = cx.background_spawn(async move { list_branches(&root) });
            self._task = cx.spawn(async move |this, cx| {
                let branches = load.await;
                this.update(cx, |this, cx| {
                    match branches {
                        Ok(branches) => this.branches = branches,
                        Err(error) => this.error = Some(error),
                    }
                    cx.notify();
                })
                .ok();
            });
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) -> bool {
        let open = std::mem::take(&mut self.open);
        if open {
            cx.notify();
        }
        open
    }

    /// `git switch`, or `git switch -c` when `create`. A failure (local
    /// changes in the way, a bad name) shows git's own message.
    fn switch(&mut self, branch: String, create: bool, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else { return };
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let work = cx.background_spawn(async move {
            let arguments: &[&str] = if create { &["switch", "--quiet", "-c", &branch] } else { &["switch", "--quiet", &branch] };
            git(&root, arguments).map(|_| branch.clone()).map_err(|error| error.message())
        });
        self._task = cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(branch) => {
                        this.current = Some(branch);
                        this.open = false;
                        cx.emit(BranchSwitched);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().to_string();
        let (matches, create) = filter_branches(&self.branches, &query);
        if let Some(branch) = matches.first() {
            self.switch(branch.to_string(), false, cx);
        } else if let Some(name) = create {
            self.switch(name, true, cx);
        }
    }
}

/// Local branches, most recently committed first.
fn list_branches(root: &Path) -> Result<Vec<String>, String> {
    git(root, &["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)", "refs/heads"])
        .map(|output| output.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect())
        .map_err(|error| error.message())
}

/// Branches containing the query (any case), and the name to create when
/// no branch has exactly that name. Spaces become dashes, as branch names
/// cannot have them.
fn filter_branches<'a>(branches: &'a [String], query: &str) -> (Vec<&'a str>, Option<String>) {
    let query = query.trim();
    let needle = query.to_lowercase();
    let matches = branches
        .iter()
        .filter(|branch| branch.to_lowercase().contains(&needle))
        .map(String::as_str)
        .collect();
    let name = query.split_whitespace().collect::<Vec<_>>().join("-");
    let create = (!name.is_empty() && !branches.iter().any(|branch| *branch == name)).then_some(name);
    (matches, create)
}

impl Render for BranchPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        let label = self.current.clone().unwrap_or_else(|| "Detached HEAD".to_string());
        let trigger = h_flex()
            .id("branch-picker")
            .min_w(px(0.))
            .h(px(22.))
            .px(px(6.))
            .mx(px(-6.))
            .gap(px(4.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(self.open, |this| this.bg(colors.element_active))
            .hover(|style| style.bg(colors.element_hover))
            .when(!self.open, |this| this.tooltip(Tooltip::text("Switch or create a branch")))
            .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
            .child(Icon::new(IconName::GitBranch).size(IconSize::XSmall).color(Color::Muted))
            .child(div().min_w(px(0.)).child(Label::new(label).size(LabelSize::Small).weight(FontWeight::MEDIUM).truncate()))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::XSmall).color(Color::Placeholder));

        let menu = self.open.then(|| {
            let query = self.search.read(cx).text().to_string();
            let (matches, create) = filter_branches(&self.branches, &query);
            let row = |id: ElementId, icon: IconName, label: String, selected: bool| {
                h_flex()
                    .id(id)
                    .h(px(30.))
                    .px(px(8.))
                    .gap(px(8.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.element_hover))
                    .child(Icon::new(icon).size(IconSize::XSmall).color(if selected { Color::Accent } else { Color::Muted }))
                    .child(div().flex_1().min_w(px(0.)).child(Label::new(label).size(LabelSize::Small).truncate()))
            };
            let rows: Vec<AnyElement> = matches
                .iter()
                .map(|branch| {
                    let selected = self.current.as_deref() == Some(*branch);
                    let name = branch.to_string();
                    row(
                        ElementId::Name(format!("branch:{branch}").into()),
                        if selected { IconName::Check } else { IconName::GitBranch },
                        name.clone(),
                        selected,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.current.as_deref() == Some(name.as_str()) {
                            this.open = false;
                            cx.notify();
                        } else {
                            this.switch(name.clone(), false, cx);
                        }
                    }))
                    .into_any_element()
                })
                .collect();
            let create_row = create.map(|name| {
                row("branch-create".into(), IconName::Plus, format!("Create branch {name}"), false)
                    .on_click(cx.listener(move |this, _, _, cx| this.switch(name.clone(), true, cx)))
            });
            v_flex()
                .id("branch-menu")
                .w(px(280.))
                .p(px(6.))
                .gap(px(2.))
                .rounded(px(12.))
                .bg(crate::ui::overlay_background(&colors))
                .shadow_lg()
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.open = false;
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .h(px(30.))
                        .px(px(8.))
                        .mb(px(4.))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .bg(colors.element_background)
                        .text_size(px(12.5))
                        .key_context("BranchSearch")
                        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| this.submit(cx)))
                        .child(Icon::new(IconName::Search).size(IconSize::XSmall).color(Color::Muted))
                        .child(div().flex_1().min_w(px(0.)).child(self.search.clone()))
                        .when(self.busy, |this| this.child(Spinner::new().size(IconSize::XSmall))),
                )
                .child(div().id("branch-list").max_h(px(260.)).overflow_y_scroll().children(rows))
                .children(create_row)
                .children(self.error.clone().map(|error| {
                    div().px(px(8.)).py(px(4.)).child(Label::new(error).size(LabelSize::XSmall).color(Color::Error))
                }))
        });

        div()
            .relative()
            .min_w(px(0.))
            .child(trigger)
            .when_some(menu, |this, menu| {
                // Anchored at the trigger's middle with equal padding, so it
                // opens below, or above when there is no room (the Changes bar).
                this.child(
                    div().absolute().top(px(11.)).left(px(-6.)).child(
                        deferred(anchored().anchor(Corner::TopLeft).child(div().py(px(16.)).child(menu))).with_priority(1),
                    ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_branches_and_offers_to_create_new_names() {
        let branches = vec!["main".to_string(), "feat/Login".to_string(), "fix-login".to_string()];
        let (matches, create) = filter_branches(&branches, "login");
        assert_eq!(matches, ["feat/Login", "fix-login"]);
        assert_eq!(create.as_deref(), Some("login"));
        let (matches, create) = filter_branches(&branches, " main ");
        assert_eq!(matches, ["main"]);
        assert_eq!(create, None);
        let (_, create) = filter_branches(&branches, "new  thing");
        assert_eq!(create.as_deref(), Some("new-thing"));
        let (matches, create) = filter_branches(&branches, "");
        assert_eq!(matches.len(), 3);
        assert_eq!(create, None);
    }
}
