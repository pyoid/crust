//! "Open in": the project in an editor found on PATH, the file manager or the
//! terminal drawer. The pick is remembered in the `open_in` setting; Ctrl+E
//! opens it again.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gpui::{AnyElement, Context, Pixels, Point, Window, anchored, deferred, div, px};
use serde_json::json;

use super::{HubView, OpenInFavourite};
use crate::settings::{self, Settings};
use crate::ui::prelude::*;

/// (setting id, name, programs to look for on PATH).
const EDITORS: &[(&str, &str, &[&str])] = &[
    ("zed", "Zed", &["zed.exe", "zed", "zeditor"]),
    ("cursor", "Cursor", &["cursor.cmd", "cursor"]),
    ("vscode", "VS Code", &["code.cmd", "code"]),
    ("windsurf", "Windsurf", &["windsurf.cmd", "windsurf"]),
    ("idea", "IntelliJ IDEA", &["idea64.exe", "idea.cmd", "idea"]),
];

#[derive(Clone, Debug, PartialEq)]
pub(super) enum OpenIn {
    Editor { id: &'static str, name: &'static str, program: PathBuf },
    Files,
    Terminal,
}

impl OpenIn {
    fn id(&self) -> &'static str {
        match self {
            OpenIn::Editor { id, .. } => id,
            OpenIn::Files => "explorer",
            OpenIn::Terminal => "terminal",
        }
    }

    fn name(&self) -> &'static str {
        match self {
            OpenIn::Editor { name, .. } => name,
            OpenIn::Files if cfg!(windows) => "Explorer",
            OpenIn::Files if cfg!(target_os = "macos") => "Finder",
            OpenIn::Files => "Files",
            OpenIn::Terminal => "Terminal",
        }
    }

    fn icon(&self) -> IconName {
        match self {
            OpenIn::Editor { .. } => IconName::AppWindow,
            OpenIn::Files => IconName::FolderOpen,
            OpenIn::Terminal => IconName::Terminal,
        }
    }
}

/// Editors installed in `directories` (PATH), then the file manager and terminal.
fn choices_in(directories: &[PathBuf]) -> Vec<OpenIn> {
    let mut choices: Vec<OpenIn> = EDITORS
        .iter()
        .filter_map(|(id, name, programs)| {
            let program = programs
                .iter()
                .flat_map(|program| directories.iter().map(move |directory| directory.join(program)))
                .find(|candidate| candidate.is_file())?;
            Some(OpenIn::Editor { id, name, program })
        })
        .collect();
    choices.extend([OpenIn::Files, OpenIn::Terminal]);
    choices
}

/// Looked up once: installing an editor shows up after a restart.
fn choices() -> &'static [OpenIn] {
    static CHOICES: OnceLock<Vec<OpenIn>> = OnceLock::new();
    CHOICES.get_or_init(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        choices_in(&std::env::split_paths(&path).collect::<Vec<_>>())
    })
}

/// The remembered pick when it is still there, else the first choice.
fn favourite<'a>(setting: &str, choices: &'a [OpenIn]) -> &'a OpenIn {
    choices
        .iter()
        .find(|choice| choice.id() == setting)
        .unwrap_or(&choices[0])
}

fn open_folder(path: &Path) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    crate::platform::command(program).arg(path).spawn().map(drop)
}

impl HubView {
    fn open_in(&mut self, choice: &OpenIn, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = &self.active_chat else { return };
        let path = chat.read(cx).workspace().to_path_buf();
        let result = match choice {
            // A `.cmd` started directly gets its argument quoted safely by std.
            OpenIn::Editor { program, .. } => crate::platform::command(program).arg(&path).spawn().map(drop),
            OpenIn::Files => open_folder(&path),
            OpenIn::Terminal => {
                self.open_terminal_drawer(window, cx);
                Ok(())
            }
        };
        if let Err(error) = result {
            self.notice = Some((format!("Could not open {}: {error}", choice.name()), Color::Warning));
            cx.notify();
        }
    }

    pub(super) fn open_in_favourite(&mut self, _: &OpenInFavourite, window: &mut Window, cx: &mut Context<Self>) {
        let choice = favourite(&Settings::get(cx).open_in, choices()).clone();
        self.open_in(&choice, window, cx);
    }

    /// A split button: the favourite, and a menu of every choice.
    pub(super) fn render_open_in_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = favourite(&Settings::get(cx).open_in, choices()).clone();
        h_flex()
            .rounded(px(6.))
            .border_1()
            .border_color(colors.border_variant)
            .child(
                Button::new("open-in", format!("Open in {}", current.name()))
                    .icon(current.icon())
                    .style(ButtonStyle::Subtle)
                    .tooltip(Tooltip::with_keys("Open this project", "⌘E"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_in_favourite(&OpenInFavourite, window, cx))),
            )
            .child(div().w(px(1.)).h(px(16.)).bg(colors.border_variant))
            .child(
                IconButton::new("open-in-menu", IconName::ChevronDown)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .tooltip(Tooltip::text("Open in…"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_in_menu = Some(window.mouse_position());
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_open_in_menu(&self, position: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = favourite(&Settings::get(cx).open_in, choices()).id();
        let items = choices().iter().enumerate().map(|(index, choice)| {
            let picked = choice.id() == current;
            let (icon, name) = (choice.icon(), choice.name());
            let choice = choice.clone();
            h_flex()
                .id(("open-in-choice", index))
                .h(px(32.))
                .px(px(10.))
                .gap(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(colors.element_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_in_menu = None;
                    settings::set(cx, "open_in", json!(choice.id()));
                    this.open_in(&choice, window, cx);
                }))
                .child(Icon::new(icon).size(IconSize::Small).color(Color::Muted))
                .child(div().flex_1().child(Label::new(name)))
                .when(picked, |this| this.child(Icon::new(IconName::Check).size(IconSize::Small).color(Color::Accent)))
        });
        deferred(
            anchored().position(position).child(
                v_flex()
                    .id("open-in-menu-list")
                    .w(px(220.))
                    .p(px(6.))
                    .rounded(px(12.))
                    .bg(crate::ui::overlay_background(&colors))
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.open_in_menu = None;
                        cx.notify();
                    }))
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
    fn finds_editors_on_path_and_keeps_the_favourite() {
        let directory = std::env::temp_dir().join(format!("crust-open-in-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("code.cmd"), "").unwrap();
        let choices = choices_in(std::slice::from_ref(&directory));
        std::fs::remove_dir_all(&directory).ok();

        let ids: Vec<_> = choices.iter().map(OpenIn::id).collect();
        assert_eq!(ids, ["vscode", "explorer", "terminal"]);
        assert_eq!(favourite("terminal", &choices).id(), "terminal");
        // Uninstalled or unset: the first choice.
        assert_eq!(favourite("zed", &choices).id(), "vscode");
        assert_eq!(favourite("", &choices).id(), "vscode");
    }
}
