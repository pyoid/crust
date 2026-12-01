//! Project actions: scripts found in the project (package.json, Cargo,
//! Makefile, and your own in `.crust/actions.json`), run in a new terminal tab.

use std::fs;
use std::path::Path;

use gpui::{AnyElement, Context, Pixels, Point, Window, anchored, deferred, div, px};
use serde_json::Value;

use super::HubView;
use crate::ui::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Script {
    pub name: String,
    pub command: String,
}

fn script(name: impl Into<String>, command: impl Into<String>) -> Script {
    Script { name: name.into(), command: command.into() }
}

/// Every script, yours first. Reads a few small files: call on demand.
pub(super) fn detect(root: &Path) -> Vec<Script> {
    let read = |name: &str| fs::read_to_string(root.join(name)).ok();
    let mut scripts = read(".crust/actions.json").map(|text| custom(&text)).unwrap_or_default();
    if let Some(text) = read("package.json") {
        let manager = if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
            "bun"
        } else if root.join("pnpm-lock.yaml").exists() {
            "pnpm"
        } else if root.join("yarn.lock").exists() {
            "yarn"
        } else {
            "npm"
        };
        scripts.extend(package_scripts(&text, manager));
    }
    if root.join("Cargo.toml").exists() {
        scripts.extend([script("cargo run", "cargo run"), script("cargo test", "cargo test")]);
    }
    if let Some(text) = read("Makefile").or_else(|| read("makefile")) {
        scripts.extend(make_targets(&text).into_iter().map(|target| script(format!("make {target}"), format!("make {target}"))));
    }
    scripts
}

/// `[{"name": "Deploy", "command": "./deploy.sh"}]`; bad entries are skipped.
fn custom(text: &str) -> Vec<Script> {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|item| {
            let name = item["name"].as_str()?.trim();
            let command = item["command"].as_str()?.trim();
            (!name.is_empty() && !command.is_empty()).then(|| script(name, command))
        })
        .collect()
}

fn package_scripts(text: &str, manager: &str) -> Vec<Script> {
    let Ok(value) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    value["scripts"]
        .as_object()
        .into_iter()
        .flatten()
        // The name is typed into a shell: a repo must not smuggle `; other command` in.
        .filter(|(name, _)| name.chars().all(|c| c.is_ascii_alphanumeric() || "-_:.@/".contains(c)))
        .map(|(name, _)| script(name.as_str(), format!("{manager} run {name}")))
        .collect()
}

/// Rule names at the start of a line: `build:`, not `.PHONY:`, `X := 1` or `%.o:`.
fn make_targets(text: &str) -> Vec<String> {
    let mut targets: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((head, rest)) = line.split_once(':') else { continue };
        if rest.starts_with('=') || head.contains('=') || head.starts_with(['\t', ' ', '.']) {
            continue;
        }
        for target in head.split_whitespace() {
            if target.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c)) && !targets.iter().any(|t| t == target) {
                targets.push(target.to_string());
            }
        }
    }
    targets
}

impl HubView {
    /// The active chat's project and its scripts, read now.
    pub(super) fn refresh_scripts(&mut self, cx: &Context<Self>) {
        self.scripts = self.active_chat.as_ref().map(|chat| {
            let workspace = chat.read(cx).workspace().to_path_buf();
            let scripts = detect(&workspace);
            (workspace, scripts)
        });
    }

    /// Cached scripts of the active chat's project.
    pub(super) fn active_scripts(&self, cx: &Context<Self>) -> &[Script] {
        let workspace = self.active_chat.as_ref().map(|chat| chat.read(cx).workspace());
        match &self.scripts {
            Some((path, scripts)) if Some(path.as_path()) == workspace => scripts,
            _ => &[],
        }
    }

    /// A new terminal tab in the project, with the command typed and run.
    pub(super) fn run_script(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.run_menu = None;
        let Some(chat) = &self.active_chat else { return };
        let workspace = chat.read(cx).workspace().to_path_buf();
        self.terminal_open = true;
        self.add_terminal(&workspace, window, cx);
        if let Some(terminal) = self.terminals.get(&workspace).and_then(|tabs| tabs.newest()) {
            terminal.read(cx).run(command);
        }
    }

    pub(super) fn render_run_button(&self, cx: &mut Context<Self>) -> AnyElement {
        // Bordered like the "Open in" button beside it.
        div()
            .rounded(px(6.))
            .border_1()
            .border_color(cx.theme().colors.border_variant)
            .child(
                Button::new("run-script", "Run")
                    .icon(IconName::Play)
                    .style(ButtonStyle::Subtle)
                    .tooltip(Tooltip::text("Run a project script in the terminal"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.refresh_scripts(cx);
                        this.run_menu = Some(window.mouse_position());
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_run_menu(&self, position: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let scripts = self.active_scripts(cx).to_vec();
        let empty = scripts.is_empty().then(|| {
            v_flex()
                .px(px(10.))
                .py(px(8.))
                .gap(px(4.))
                .child(Label::new("No scripts found"))
                .child(
                    Label::new("Add your own in .crust/actions.json")
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
        });
        let items = scripts.into_iter().enumerate().map(|(index, item)| {
            let command = item.command.clone();
            h_flex()
                .id(("run-script-item", index))
                .h(px(32.))
                .px(px(10.))
                .gap(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(colors.element_hover))
                .on_click(cx.listener(move |this, _, window, cx| this.run_script(&command, window, cx)))
                .child(Icon::new(IconName::Play).size(IconSize::XSmall).color(Color::Muted))
                .child(div().flex_none().child(Label::new(item.name.clone())))
                .when(item.name != item.command, |this| {
                    this.child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(Label::new(item.command).size(LabelSize::Small).color(Color::Muted).truncate()),
                    )
                })
        });
        deferred(
            anchored().position(position).child(
                v_flex()
                    .id("run-menu")
                    .w(px(280.))
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .p(px(6.))
                    .rounded(px(12.))
                    .bg(crate::ui::overlay_background(&colors))
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.run_menu = None;
                        cx.notify();
                    }))
                    .children(empty)
                    .children(items),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_scripts_use_the_project_manager() {
        let scripts = package_scripts(r#"{"scripts":{"dev":"vite","test":"vitest"}}"#, "pnpm");
        assert_eq!(scripts, [script("dev", "pnpm run dev"), script("test", "pnpm run test")]);
        assert!(package_scripts("{ broken", "npm").is_empty());
        assert!(package_scripts(r#"{"scripts":{"x; rm -rf ~":"a","a&b":"b","$(id)":"c"}}"#, "npm").is_empty());
        assert!(package_scripts(r#"{"name":"x"}"#, "npm").is_empty());
    }

    #[test]
    fn make_targets_skip_specials_and_variables() {
        let makefile = "CC := gcc\nX = 1\nall: build\n\nbuild test: deps\n\tcargo build\n.PHONY: clean\nclean:\n%.o: %.c\nbuild:\nY ?= a:b\n";
        assert_eq!(make_targets(makefile), ["all", "build", "test", "clean"]);
    }

    #[test]
    fn custom_actions_skip_bad_entries() {
        let actions = custom(r#"[{"name":"Deploy","command":"./deploy.sh"},{"name":"x"},{"name":" ","command":"y"},7]"#);
        assert_eq!(actions, [script("Deploy", "./deploy.sh")]);
        assert!(custom("nope").is_empty());
    }

    #[test]
    fn detects_every_kind_with_yours_first() {
        let root = std::env::temp_dir().join(format!("crust-scripts-{}", std::process::id()));
        fs::create_dir_all(root.join(".crust")).unwrap();
        fs::write(root.join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        fs::write(root.join("bun.lock"), "").unwrap();
        fs::write(root.join("Cargo.toml"), "").unwrap();
        fs::write(root.join("Makefile"), "lint:\n").unwrap();
        fs::write(root.join(".crust/actions.json"), r#"[{"name":"Hi","command":"echo hi"}]"#).unwrap();
        let commands: Vec<String> = detect(&root).into_iter().map(|s| s.command).collect();
        fs::remove_dir_all(&root).ok();
        assert_eq!(commands, ["echo hi", "bun run dev", "cargo run", "cargo test", "make lint"]);
    }
}
