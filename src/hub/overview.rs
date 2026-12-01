//! The Overview panel (right dock): what this chat is doing at a glance, as a
//! stack of foldable sections like Claude Code's side panel. Which sections
//! show, and in what order, is the `panel_sections` setting, so people (and
//! pi) can change it; the Customize row at the bottom toggles them.

use gpui::{AnyElement, Context, FontWeight, div, px};
use serde_json::json;

use super::{HubView, PanelKind};
use crate::settings::{self, PANEL_SECTIONS, Settings};
use crate::ui::prelude::*;

fn section_title(key: &str) -> &'static str {
    match key {
        "workspace" => "Workspace",
        "context" => "Context",
        "usage" => "Usage limits",
        "tasks" => "Tasks",
        _ => "Changes",
    }
}

impl HubView {
    pub(super) fn render_overview(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let Some(chat) = self.active_chat.clone() else {
            // One playful moment: the empty state.
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .px(px(24.))
                .child(super::home::mark(40.))
                .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("Nothing in the oven yet"))
                .child(
                    Label::new("Open a chat to see its folder, context, limits and changes here.")
                        .color(Color::Muted),
                )
                .into_any_element();
        };
        let sections = Settings::get(cx).panel_sections.clone();

        let bar = |fraction: f32, width: Option<f32>| {
            let fraction = fraction.clamp(0., 1.);
            let fill = if fraction >= 0.9 { colors.warning } else { colors.text_accent };
            div()
                .h(px(6.))
                .map(|this| match width {
                    Some(width) => this.w(px(width)),
                    None => this.w_full(),
                })
                .rounded_full()
                .bg(colors.text.opacity(0.1))
                .child(div().h_full().w(gpui::relative(fraction)).rounded_full().bg(fill))
        };

        let mut stack = v_flex().w_full().py(px(4.));
        for (index, key) in sections.iter().enumerate() {
            let key = key.clone();
            let folded = self.overview_folded.contains(&key);
            let chat_ref = chat.read(cx);
            // The value on the right of each title row, and the section body.
            let (value, body): (Option<AnyElement>, Option<AnyElement>) = match key.as_str() {
                "workspace" => {
                    let path = chat_ref.workspace().to_path_buf();
                    let name = self
                        .workspaces
                        .iter()
                        .find(|entry| entry.path == path)
                        .map(|entry| entry.name.to_string())
                        .unwrap_or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    let reveal = path.clone();
                    let edit = path.clone();
                    let terminal = path.clone();
                    let branch = self
                        .diff_panel
                        .read(cx)
                        .branch()
                        .and_then(|branch| branch.name.clone());
                    (
                        Some(Label::new(name).color(Color::Muted).into_any_element()),
                        Some(
                            v_flex()
                                .gap(px(10.))
                                .children(branch.map(|branch| {
                                    h_flex()
                                        .gap(px(6.))
                                        .child(Icon::new(IconName::GitBranch).size(IconSize::XSmall).color(Color::Muted))
                                        .child(Label::new(branch).size(LabelSize::Small).truncate())
                                }))
                                .child(
                                    div()
                                        .id("overview-path")
                                        .tooltip(Tooltip::text(crate::sessions::display_path(&path)))
                                        .child(
                                            Label::new(tail_path(&crate::sessions::display_path(&path), 38))
                                                .size(LabelSize::Small)
                                                .color(Color::Muted),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_wrap()
                                        .gap(px(8.))
                                        .child(
                                            Button::new("overview-reveal", "Explorer")
                                                .icon(IconName::FolderOpen)
                                                .tooltip(Tooltip::text("Show the folder in Explorer"))
                                                .on_click(move |_, _, _| crate::platform::reveal_in_file_manager(&reveal)),
                                        )
                                        .child(
                                            Button::new("overview-editor", "Editor")
                                                .icon(IconName::File)
                                                .tooltip(Tooltip::text("Open the folder in your editor"))
                                                .on_click(move |_, _, _| crate::platform::open_in_editor(&edit)),
                                        )
                                        .child(
                                            Button::new("overview-terminal", "Terminal")
                                                .icon(IconName::Terminal)
                                                .tooltip(Tooltip::text("Open a terminal in this folder"))
                                                .on_click(move |_, _, _| crate::platform::open_terminal(&terminal)),
                                        ),
                                )
                                .into_any_element(),
                        ),
                    )
                }
                "context" => match chat_ref.context_view() {
                    Some((fraction, tokens, window)) => {
                        let detail = match (tokens, window) {
                            (Some(tokens), Some(window)) => format!("{} of {} tokens", short_tokens(tokens), short_tokens(window)),
                            (None, Some(window)) => format!("{} token window", short_tokens(window)),
                            _ => "This model doesn't report its window".to_string(),
                        };
                        let compact_chat = chat.clone();
                        (
                            Some(
                                h_flex()
                                    .gap(px(8.))
                                    .child(Label::new(format!("{:.0}%", fraction * 100.)).color(Color::Muted))
                                    .child(bar(fraction, Some(40.)))
                                    .into_any_element(),
                            ),
                            Some(
                                v_flex()
                                    .gap(px(8.))
                                    .child(bar(fraction, None))
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .child(Label::new(detail).size(LabelSize::Small).color(Color::Muted))
                                            .child(
                                                Button::new("overview-compact", "Compact")
                                                    .size(ButtonSize::Compact)
                                                    .on_click(move |_, window, cx| {
                                                        compact_chat.update(cx, |chat, cx| chat.compact_now(window, cx))
                                                    }),
                                            ),
                                    )
                                    .into_any_element(),
                            ),
                        )
                    }
                    None => (Some(Label::new("Not measured yet").color(Color::Muted).into_any_element()), None),
                },
                "usage" => {
                    let limits = chat_ref.limits_view();
                    if limits.is_empty() {
                        (
                            Some(Label::new("None reported").color(Color::Muted).into_any_element()),
                            None,
                        )
                    } else {
                        let highest = limits.iter().map(|limit| limit.percent).fold(0., f32::max);
                        (
                            Some(Label::new(format!("{highest:.0}%")).color(Color::Muted).into_any_element()),
                            Some(
                                v_flex()
                                    .gap(px(12.))
                                    .children(limits.into_iter().map(|limit| {
                                        v_flex()
                                            .gap(px(6.))
                                            .child(
                                                h_flex()
                                                    .gap(px(8.))
                                                    .child(div().flex_1().child(Label::new(limit.name)))
                                                    .child(Label::new(format!("{:.0}%", limit.percent)).color(Color::Muted)),
                                            )
                                            .child(bar(limit.percent / 100., None))
                                            .children(limit.resets.map(|resets| {
                                                Label::new(resets).size(LabelSize::Small).color(Color::Muted)
                                            }))
                                    }))
                                    .into_any_element(),
                            ),
                        )
                    }
                }
                "tasks" => {
                    let tasks = chat_ref.tasks_view();
                    if tasks.is_empty() {
                        (Some(Label::new("None").color(Color::Muted).into_any_element()), None)
                    } else {
                        let done = tasks.iter().filter(|(_, status)| status == "completed").count();
                        (
                            Some(Label::new(format!("{done} of {}", tasks.len())).color(Color::Muted).into_any_element()),
                            Some(
                                v_flex()
                                    .gap(px(6.))
                                    .children(tasks.into_iter().map(|(content, status)| {
                                        let (icon, color) = match status.as_str() {
                                            "completed" => (IconName::Check, Color::Success),
                                            "in_progress" => (IconName::LoadCircle, Color::Accent),
                                            _ => (IconName::Dash, Color::Placeholder),
                                        };
                                        h_flex()
                                            .items_start()
                                            .gap(px(8.))
                                            .child(div().pt(px(2.)).child(Icon::new(icon).size(IconSize::Small).color(color)))
                                            .child(div().flex_1().min_w(px(0.)).child(Label::new(content).size(LabelSize::Small)))
                                    }))
                                    .into_any_element(),
                            ),
                        )
                    }
                }
                _ => {
                    let files: Vec<(String, usize, usize)> = self
                        .diff_panel
                        .read(cx)
                        .files()
                        .map(|files| files.iter().map(|f| (f.path.clone(), f.additions, f.deletions)).collect())
                        .unwrap_or_default();
                    if files.is_empty() {
                        (Some(Label::new("None").color(Color::Muted).into_any_element()), None)
                    } else {
                        let added: usize = files.iter().map(|f| f.1).sum();
                        let removed: usize = files.iter().map(|f| f.2).sum();
                        (
                            Some(
                                h_flex()
                                    .gap(px(6.))
                                    .child(Label::new(format!("+{added}")).color(Color::Success))
                                    .child(Label::new(format!("−{removed}")).color(Color::Error))
                                    .into_any_element(),
                            ),
                            Some(
                                v_flex()
                                    .gap(px(2.))
                                    .children(files.into_iter().enumerate().map(|(row, (path, added, removed))| {
                                        let name = std::path::Path::new(&path)
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or(path.clone());
                                        h_flex()
                                            .id(("overview-change", row))
                                            .h(px(32.))
                                            .px(px(8.))
                                            .mx(px(-8.))
                                            .gap(px(8.))
                                            .rounded(px(8.))
                                            .cursor_pointer()
                                            .hover(|style| style.bg(colors.ghost_element_hover))
                                            .tooltip(Tooltip::text(path.clone()))
                                            .on_click(cx.listener(|this, _, _, cx| this.show_panel(PanelKind::Diff, cx)))
                                            .child(Icon::new(IconName::Diff).size(IconSize::Small).color(Color::Muted))
                                            .child(div().flex_1().min_w(px(0.)).child(Label::new(super::home::shorten(&name, 28))))
                                            .child(Label::new(format!("+{added}")).size(LabelSize::Small).color(Color::Success))
                                            .child(Label::new(format!("−{removed}")).size(LabelSize::Small).color(Color::Error))
                                    }))
                                    .into_any_element(),
                            ),
                        )
                    }
                }
            };

            let has_body = body.is_some();
            let fold_key = key.clone();
            stack = stack
                .when(index > 0, |this| this.child(div().mx(px(16.)).h(px(1.)).bg(colors.border_variant)))
                .child(
                    h_flex()
                        .id(gpui::ElementId::Name(format!("overview-{key}").into()))
                        .h(px(44.))
                        .px(px(16.))
                        .gap(px(6.))
                        .when(has_body, |this| {
                            this.cursor_pointer()
                                .hover(|style| style.bg(colors.ghost_element_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.overview_folded.remove(&fold_key) {
                                        this.overview_folded.insert(fold_key.clone());
                                    }
                                    cx.notify();
                                }))
                        })
                        .child(div().text_size(px(15.)).child(section_title(&key)))
                        .when(has_body, |this| {
                            this.child(
                                Icon::new(if folded { IconName::ChevronRight } else { IconName::ChevronDown })
                                    .size(IconSize::XSmall)
                                    .color(Color::Muted),
                            )
                        })
                        .child(div().flex_1())
                        .children(value),
                )
                .when_some(body.filter(|_| !folded), |this, body| {
                    this.child(div().px(px(16.)).pb(px(16.)).child(body))
                });
        }

        // Customize: choose which sections show.
        let current = sections.clone();
        let customize = v_flex()
            .px(px(8.))
            .pt(px(8.))
            .pb(px(12.))
            .child(
                h_flex()
                    .id("overview-customize")
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.ghost_element_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.overview_customize = !this.overview_customize;
                        cx.notify();
                    }))
                    .child(Icon::new(IconName::Sliders).size(IconSize::Small).color(Color::Muted))
                    .child(Label::new("Customize").color(Color::Muted)),
            )
            .when(self.overview_customize, |this| {
                this.children(PANEL_SECTIONS.iter().map(|section| {
                    let shown = current.iter().any(|item| item == section);
                    let current = current.clone();
                    let section = *section;
                    h_flex()
                        .id(gpui::ElementId::Name(format!("overview-toggle-{section}").into()))
                        .h(px(32.))
                        .px(px(8.))
                        .gap(px(8.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.ghost_element_hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            // Keep the default order for what is shown.
                            let next: Vec<&str> = PANEL_SECTIONS
                                .iter()
                                .copied()
                                .filter(|item| (*item == section) != current.iter().any(|c| c == item))
                                .collect();
                            settings::set(cx, "panel_sections", json!(next));
                        }))
                        .child(
                            div().w(px(16.)).flex().justify_center().when(shown, |this| {
                                this.child(Icon::new(IconName::Check).size(IconSize::Small).color(Color::Accent))
                            }),
                        )
                        .child(Label::new(section_title(section)))
                }))
            });

        div()
            .id("overview")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.overview_scroll)
            .child(stack)
            .child(customize)
            .children(crate::ui::scrollbar(&self.overview_scroll, cx))
            .into_any_element()
    }
}

/// The end of a long path: "…\\windowpane\\chats" keeps what tells folders apart.
fn tail_path(path: &str, max: usize) -> String {
    let count = path.chars().count();
    if count <= max {
        return path.to_string();
    }
    let tail: String = path.chars().skip(count - (max - 1)).collect();
    format!("…{tail}")
}

/// 6400 → "6.4k", 1_000_000 → "1M".
fn short_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        let millions = tokens as f64 / 1_000_000.;
        if millions.fract() < 0.05 { format!("{millions:.0}M") } else { format!("{millions:.1}M") }
    } else if tokens >= 1000 {
        let thousands = tokens as f64 / 1000.;
        if thousands >= 100. || thousands.fract() < 0.05 { format!("{thousands:.0}k") } else { format!("{thousands:.1}k") }
    } else {
        tokens.to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_paths_keep_their_end() {
        assert_eq!(super::tail_path("C:\\a\\b", 20), "C:\\a\\b");
        assert_eq!(super::tail_path("abcdefghij", 5), "…ghij");
    }

    #[test]
    fn tokens_read_short() {
        assert_eq!(super::short_tokens(6_400), "6.4k");
        assert_eq!(super::short_tokens(200_000), "200k");
        assert_eq!(super::short_tokens(1_000_000), "1M");
        assert_eq!(super::short_tokens(512), "512");
    }
}
