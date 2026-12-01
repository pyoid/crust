//! Composer controls in Claude's order (attach and voice on the left; usage,
//! permissions and model on the right) and the pinned goal and task list the
//! agent plugin publishes.

use gpui::{AnyElement, Context, Corner, Focusable, MouseButton, Window, anchored, deferred, div, px};
use serde_json::json;

use super::{ChatView, CyclePermission};
use crate::settings::{self, Settings};
use crate::ui::prelude::*;

pub(super) const TODOS_KEY: &str = "crust:todos";
pub(super) const GOAL_KEY: &str = "crust:goal";

/// (setting value, label, what it does, icon).
const MODES: [(&str, &str, &str, IconName); 5] = [
    ("ask", "Ask before changes", "pi asks before it edits a file or runs a command", IconName::ShieldCheck),
    ("edits", "Accept edits", "File edits run, commands ask first", IconName::Pencil),
    ("auto", "Auto", "A model approves safe steps and asks about risky ones", IconName::Sparkle),
    ("plan", "Plan", "pi reads and plans, and changes nothing", IconName::Map),
    ("full", "Full access", "Everything runs without asking, like plain pi", IconName::Zap),
];

/// (setting value, label, what it adds, icon).
const EXPERIENCES: [(&str, &str, &str, IconName); 3] = [
    ("classic", "Classic", "pi as it ships: the smallest prompt, nothing added", IconName::Terminal),
    ("everyday", "Everyday", "Plan mode with a plan card, /goal and a live task list", IconName::ListChecks),
    ("agentic", "Agentic", "Everyday plus subagents that work in parallel", IconName::Users),
];

/// Plan mode comes with the everyday and agentic experiences.
fn available_modes(cx: &gpui::App) -> Vec<&'static (&'static str, &'static str, &'static str, IconName)> {
    let classic = Settings::get(cx).pi_experience == "classic";
    MODES.iter().filter(|(value, ..)| !(classic && *value == "plan")).collect()
}

/// A task from the plugin's `todo_write`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Task {
    pub content: String,
    pub status: String,
}

pub(super) fn parse_tasks(text: &str) -> Vec<Task> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|task| {
            Some(Task {
                content: task["content"].as_str()?.to_string(),
                status: task["status"].as_str().unwrap_or("pending").to_string(),
            })
        })
        .collect()
}

impl ChatView {
    pub(super) fn cycle_permission(&mut self, _: &CyclePermission, _: &mut Window, cx: &mut Context<Self>) {
        let current = Settings::get(cx).permission_mode.clone();
        let modes = available_modes(cx);
        let index = modes.iter().position(|(value, ..)| *value == current).unwrap_or(0);
        let next = modes[(index + 1) % modes.len()].0;
        self.set_permission_mode(next, cx);
    }

    fn set_permission_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        let current = Settings::get(cx).permission_mode.clone();
        if mode == "plan" && current != "plan" {
            self.mode_before_plan = current;
        }
        settings::set(cx, "permission_mode", json!(mode));
        cx.notify();
    }

    /// Plan mode on, or back to the mode it was turned on from.
    pub(super) fn set_plan_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        let in_plan = Settings::get(cx).permission_mode == "plan";
        if on != in_plan {
            let mode = if on { "plan".to_string() } else { self.mode_before_plan.clone() };
            self.set_permission_mode(&mode, cx);
        }
    }

    pub(super) fn render_attach_button(&self, cx: &mut Context<Self>) -> AnyElement {
        IconButton::new("attach", IconName::Plus)
            .icon_size(IconSize::Medium)
            .tooltip(Tooltip::text("Attach files"))
            .on_click(cx.listener(|this, _, window, cx| {
                let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: true,
                    prompt: None,
                });
                let composer = this.composer.clone();
                let focus = composer.read(cx).focus_handle(cx);
                window.focus(&focus);
                cx.spawn(async move |_, cx| {
                    if let Ok(Ok(Some(paths))) = paths.await {
                        composer
                            .update(cx, |composer, cx| composer.attach_paths(&paths, cx))
                            .ok();
                    }
                })
                .detach();
            }))
            .into_any_element()
    }

    pub(super) fn render_voice_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        cfg!(windows).then(|| {
            IconButton::new("voice", IconName::Microphone)
                .icon_size(IconSize::Medium)
                .tooltip(Tooltip::with_keys("Dictate", "Win+H"))
                .on_click(cx.listener(|this, _, window, cx| {
                    // Voice typing writes into whatever has focus: the composer.
                    window.focus(&this.composer.read(cx).focus_handle(cx));
                    crate::platform::start_dictation();
                }))
                .into_any_element()
        })
    }

    pub(super) fn render_permission_chip(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = Settings::get(cx).permission_mode.clone();
        let (_, label, _, icon) = MODES.iter().find(|(value, ..)| *value == current).unwrap_or(&MODES[4]);
        let narrow = self.composer_width.get() < super::NARROW_COMPOSER;
        let chip = h_flex()
            .id("permission-chip")
            .h(px(32.))
            .px(px(10.))
            .gap(px(6.))
            .rounded_full()
            .cursor_pointer()
            .when(self.permission_menu, |this| this.bg(colors.element_active))
            .hover(|style| style.bg(colors.element_hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, _, cx| {
                this.permission_menu = !this.permission_menu;
                cx.notify();
            }))
            .tooltip(Tooltip::with_keys(format!("When pi may act on its own: {label}"), "Shift+Tab"))
            .child(Icon::new(*icon).size(IconSize::XSmall).color(if current == "full" {
                Color::Muted
            } else {
                Color::Accent
            }))
            // A narrow composer keeps to the icon; the tooltip names it.
            .when(!narrow, |this| this.child(div().text_size(px(13.)).text_color(colors.text_muted).child(*label)));

        let menu = self.permission_menu.then(|| {
            let mut list = v_flex()
                .id("permission-menu")
                .w(px(400.))
                .p(px(6.))
                .rounded(px(12.))
                .bg(crate::ui::overlay_background(&colors))
                .shadow_lg()
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.permission_menu = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .px(px(10.))
                        .pt(px(4.))
                        .pb(px(6.))
                        .child(Label::new("When pi may act on its own").size(LabelSize::Small).color(Color::Muted)),
                );
            for (value, label, detail, icon) in available_modes(cx) {
                let selected = *value == current;
                let value = *value;
                list = list.child(
                    h_flex()
                        .id(value)
                        .items_start()
                        .px(px(10.))
                        .py(px(8.))
                        .gap(px(10.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |this| this.bg(colors.element_active))
                        .hover(|style| style.bg(colors.element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.permission_menu = false;
                            this.set_permission_mode(value, cx);
                        }))
                        .child(div().pt(px(2.)).child(Icon::new(*icon).size(IconSize::Small)))
                        .child(
                            v_flex()
                                .flex_1()
                                .gap(px(2.))
                                .child(Label::new(*label))
                                .child(Label::new(*detail).size(LabelSize::Small).color(Color::Muted)),
                        )
                        .when(selected, |this| this.child(Icon::new(IconName::Check).size(IconSize::Small))),
                );
            }
            let auto_model = Settings::get(cx).auto_model.clone();
            list.child(div().mx(px(6.)).my(px(6.)).h(px(1.)).bg(colors.text.opacity(0.1))).child(
                div().px(px(10.)).pb(px(4.)).child(
                    Label::new(if auto_model.is_empty() {
                        "Auto uses this chat's model. Pick another in Settings.".to_string()
                    } else {
                        format!("Auto uses {auto_model}. Change it in Settings.")
                    })
                    .size(LabelSize::Small)
                    .color(Color::Muted),
                ),
            )
        });

        div()
            .relative()
            .child(chip)
            .when_some(menu, |this, menu| {
                this.child(
                    // Opens up and to the left: the chip sits near the window's right edge.
                    div().absolute().top_0().right_0().child(
                        deferred(
                            anchored()
                                .anchor(Corner::BottomRight)
                                .snap_to_window_with_margin(px(8.))
                                .child(div().pb(px(6.)).child(menu)),
                        )
                        .with_priority(1),
                    ),
                )
            })
            .into_any_element()
    }

    /// Build | Plan, a segmented switch for plan mode (Everyday and Agentic).
    pub(super) fn render_mode_switch(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let settings = Settings::get(cx);
        if settings.pi_experience == "classic" {
            return None;
        }
        let plan = settings.permission_mode == "plan";
        let narrow = self.composer_width.get() < super::NARROW_COMPOSER;
        let colors = cx.theme().colors.clone();
        let segment = |id: &'static str, label: &'static str, icon: IconName, on: bool, tooltip: &'static str, cx: &mut Context<Self>| {
            let selected = on == plan;
            h_flex()
                .id(id)
                .h(px(26.))
                .px(px(8.))
                .gap(px(4.))
                .rounded_full()
                .cursor_pointer()
                .when(selected, |this| this.bg(colors.elevated_surface_background).shadow_sm())
                .when(!selected, |this| this.hover(|style| style.bg(colors.element_hover)))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, _, _, cx| this.set_plan_mode(on, cx)))
                .tooltip(Tooltip::with_keys(tooltip, "Shift+Tab"))
                .child(Icon::new(icon).size(IconSize::XSmall).color(if selected && on {
                    Color::Accent
                } else if selected {
                    Color::Default
                } else {
                    Color::Muted
                }))
                .when(!narrow, |this| {
                    this.child(Label::new(label).size(LabelSize::Small).color(if selected { Color::Default } else { Color::Muted }))
                })
        };
        Some(
            h_flex()
                .p(px(3.))
                .gap(px(2.))
                .rounded_full()
                .bg(colors.text.opacity(0.06))
                .child(segment("mode-build", "Build", IconName::Tool, false, "Build: pi makes the changes", cx))
                .child(segment("mode-plan", "Plan", IconName::Map, true, "Plan: pi reads and plans, and changes nothing", cx))
                .into_any_element(),
        )
    }

    /// The pi experience as a small chip; its menu switches it for the next message.
    pub(super) fn render_experience_chip(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = Settings::get(cx).pi_experience.clone();
        let (_, label, _, icon) = EXPERIENCES.iter().find(|(value, ..)| *value == current).unwrap_or(&EXPERIENCES[0]);
        let narrow = self.composer_width.get() < super::NARROW_COMPOSER;
        let chip = h_flex()
            .id("experience-chip")
            .h(px(32.))
            .px(px(10.))
            .gap(px(6.))
            .rounded_full()
            .cursor_pointer()
            .when(self.experience_menu, |this| this.bg(colors.element_active))
            .hover(|style| style.bg(colors.element_hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, _, cx| {
                this.experience_menu = !this.experience_menu;
                cx.notify();
            }))
            .tooltip(Tooltip::text(format!("Pi experience: {label}")))
            .child(Icon::new(*icon).size(IconSize::XSmall).color(Color::Muted))
            .when(!narrow, |this| this.child(div().text_size(px(13.)).text_color(colors.text_muted).child(*label)));

        let menu = self.experience_menu.then(|| {
            let mut list = v_flex()
                .id("experience-menu")
                .w(px(360.))
                .p(px(6.))
                .rounded(px(12.))
                .bg(crate::ui::overlay_background(&colors))
                .shadow_lg()
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.experience_menu = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .px(px(10.))
                        .pt(px(4.))
                        .pb(px(6.))
                        .child(Label::new("Pi experience, from your next message").size(LabelSize::Small).color(Color::Muted)),
                );
            for (value, label, detail, icon) in &EXPERIENCES {
                let selected = *value == current;
                let value = *value;
                list = list.child(
                    h_flex()
                        .id(value)
                        .items_start()
                        .px(px(10.))
                        .py(px(8.))
                        .gap(px(10.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |this| this.bg(colors.element_active))
                        .hover(|style| style.bg(colors.element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.experience_menu = false;
                            // Plan mode does not exist in classic pi.
                            if value == "classic" {
                                this.set_plan_mode(false, cx);
                            }
                            settings::set(cx, "pi_experience", json!(value));
                            cx.notify();
                        }))
                        .child(div().pt(px(2.)).child(Icon::new(*icon).size(IconSize::Small).color(if selected {
                            Color::Accent
                        } else {
                            Color::Default
                        })))
                        .child(
                            v_flex()
                                .flex_1()
                                .gap(px(2.))
                                .child(Label::new(*label))
                                .child(Label::new(*detail).size(LabelSize::Small).color(Color::Muted)),
                        )
                        .when(selected, |this| this.child(Icon::new(IconName::Check).size(IconSize::Small))),
                );
            }
            if current == "agentic" {
                let on = Settings::get(cx).autopilot;
                list = list.child(div().mx(px(6.)).my(px(6.)).h(px(1.)).bg(colors.text.opacity(0.1))).child(
                    h_flex()
                        .id("autopilot")
                        .px(px(10.))
                        .py(px(8.))
                        .gap(px(10.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.element_hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            settings::set(cx, "autopilot", json!(!on));
                            cx.notify();
                        }))
                        .child(Icon::new(IconName::Target).size(IconSize::Small).color(if on { Color::Accent } else { Color::Muted }))
                        .child(
                            v_flex()
                                .flex_1()
                                .gap(px(2.))
                                .child(Label::new("Autopilot"))
                                .child(
                                    Label::new("With a /goal set, pi keeps going until it's met")
                                        .size(LabelSize::Small)
                                        .color(Color::Muted),
                                ),
                        )
                        .child(
                            // A small switch.
                            div()
                                .w(px(30.))
                                .h(px(18.))
                                .p(px(2.))
                                .rounded_full()
                                .flex()
                                .when(on, |this| this.justify_end())
                                .bg(if on { colors.text_accent } else { colors.text.opacity(0.16) })
                                .child(div().size(px(14.)).rounded_full().bg(colors.editor_background)),
                        ),
                );
            }
            list
        });

        div()
            .relative()
            .child(chip)
            .when_some(menu, |this, menu| {
                this.child(
                    div().absolute().top_0().left_0().child(
                        deferred(
                            anchored()
                                .anchor(Corner::BottomLeft)
                                .snap_to_window_with_margin(px(8.))
                                .child(div().pb(px(6.)).child(menu)),
                        )
                        .with_priority(1),
                    ),
                )
            })
            .into_any_element()
    }

    /// The goal and task list, pinned above the composer while there are any.
    pub(super) fn render_pinned(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.tasks.is_empty() && self.goal.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let done = self.tasks.iter().filter(|task| task.status == "completed").count();
        let all_done = !self.tasks.is_empty() && done == self.tasks.len();
        let open = self.tasks_open;
        let autopilot = Settings::get(cx).autopilot && Settings::get(cx).pi_experience == "agentic";
        let has_tasks = !self.tasks.is_empty();
        // One slim strip docked on the composer: the goal, then task progress;
        // a click unfolds the task list under it.
        let strip = h_flex()
            .id("pinned-strip")
            .w_full()
            .h(px(32.))
            .pl(px(12.))
            .pr(px(4.))
            .gap(px(8.))
            .when(has_tasks, |this| {
                this.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                    this.tasks_open = !this.tasks_open;
                    cx.notify();
                }))
            })
            .when(!self.goal.is_empty(), |this| {
                this.child(Icon::new(IconName::Target).size(IconSize::XSmall).color(Color::Accent))
                    .child(Label::new("Goal").size(LabelSize::Small).color(Color::Muted))
                    .child(div().flex_1().min_w(px(0.)).child(Label::new(self.goal.clone()).size(LabelSize::Small).truncate()))
                    .when(autopilot, |this| {
                        this.child(
                            div()
                                .px(px(6.))
                                .rounded(px(6.))
                                .bg(colors.text_accent.opacity(0.16))
                                .child(Label::new("Autopilot").size(LabelSize::XSmall).color(Color::Accent)),
                        )
                    })
                    .child(
                        IconButton::new("clear-goal", IconName::Close)
                            .size(ButtonSize::Compact)
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text("Clear goal"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.clear_goal(cx)
                            })),
                    )
                    .when(has_tasks, |this| this.child(div().w(px(1.)).h(px(14.)).bg(colors.border_variant)))
            })
            .when(has_tasks, |this| {
                let share = done as f32 / self.tasks.len() as f32;
                // Without a goal, the strip leads with the step pi is on.
                let step = self.tasks.iter().find(|task| task.status == "in_progress").map(|task| task.content.clone());
                this.when(self.goal.is_empty(), |this| {
                    this.child(div().flex_1().min_w(px(0.)).children(
                        step.map(|step| Label::new(step).size(LabelSize::Small).color(Color::Muted).truncate()),
                    ))
                })
                .child(Icon::new(IconName::ListChecks).size(IconSize::XSmall).color(if all_done {
                        Color::Success
                    } else {
                        Color::Muted
                    }))
                    .child(Label::new("Tasks").size(LabelSize::Small).color(Color::Muted))
                    .child(
                        // Progress at a glance, also while the list is folded.
                        div()
                            .w(px(48.))
                            .h(px(4.))
                            .rounded_full()
                            .bg(colors.text.opacity(0.08))
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(share))
                                    .rounded_full()
                                    .bg(if all_done { colors.success } else { colors.text_accent }),
                            ),
                    )
                    .child(Label::new(format!("{done}/{}", self.tasks.len())).size(LabelSize::Small).color(Color::Muted))
                    .child(
                        div().size(px(24.)).flex().items_center().justify_center().child(
                            Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronUp })
                                .size(IconSize::XSmall)
                                .color(Color::Muted),
                        ),
                    )
            });
        let mut card = v_flex()
            .w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.elevated_surface_background)
            .child(strip);
        if open && has_tasks {
            card = card.child(div().h(px(1.)).bg(colors.border_variant));
            let mut list = v_flex().px(px(6.)).py(px(6.)).gap(px(2.));
            for task in &self.tasks {
                let current = task.status == "in_progress";
                let icon = match task.status.as_str() {
                    "completed" => Icon::new(IconName::Check).size(IconSize::Small).color(Color::Success).into_any_element(),
                    "in_progress" => Spinner::new().size(IconSize::Small).color(Color::Accent).into_any_element(),
                    _ => Icon::new(IconName::Dash).size(IconSize::Small).color(Color::Placeholder).into_any_element(),
                };
                let text = div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(LabelSize::Small.pixels())
                    .line_height(LabelSize::Small.line_height())
                    .text_color(if current { colors.text } else { colors.text_muted })
                    .when(current, |this| this.font_weight(gpui::FontWeight::MEDIUM))
                    .when(task.status == "completed", |this| this.line_through().text_color(colors.text_muted.opacity(0.7)))
                    .child(task.content.clone());
                list = list.child(
                    h_flex()
                        .gap(px(8.))
                        .px(px(6.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .when(current, |this| this.bg(colors.text_accent.opacity(0.08)))
                        .child(icon)
                        .child(text),
                );
            }
            card = card.child(list);
        }
        Some(card.into_any_element())
    }

    /// Messages waiting for the run to end, above the composer.
    pub(super) fn render_queue(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.queued.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let rows = self.queued.iter().enumerate().map(|(index, text)| {
            let text = crate::sessions::one_line(&crate::attachments::display_text(text), 200);
            h_flex()
                .h(px(30.))
                .pl(px(30.))
                .pr(px(2.))
                .gap(px(8.))
                .child(div().flex_1().min_w(px(0.)).child(Label::new(text).size(LabelSize::Small).truncate()))
                .child(
                    IconButton::new(("queued-steer", index), IconName::Zap)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text("Steer now"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if index < this.queued.len() {
                                let text = this.queued.remove(index);
                                this.send_message(&text, cx);
                            }
                        })),
                )
                .child(
                    IconButton::new(("queued-edit", index), IconName::Pencil)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text("Edit"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if index < this.queued.len() {
                                let text = this.queued.remove(index);
                                let draft = this.composer.read(cx).text().trim().to_string();
                                let text = if draft.is_empty() { text } else { format!("{text}\n\n{draft}") };
                                this.composer.update(cx, |composer, cx| composer.set_text(text, cx));
                                window.focus(&this.composer.read(cx).focus_handle(cx));
                                cx.notify();
                            }
                        })),
                )
                .child(
                    IconButton::new(("queued-remove", index), IconName::Close)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text("Remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if index < this.queued.len() {
                                this.queued.remove(index);
                                cx.notify();
                            }
                        })),
                )
        });
        Some(
            v_flex()
                .w_full()
                .px(px(6.))
                .py(px(4.))
                .rounded(px(12.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .child(
                    h_flex()
                        .gap(px(8.))
                        .px(px(8.))
                        .pt(px(4.))
                        .pb(px(2.))
                        .child(Icon::new(IconName::History).size(IconSize::XSmall).color(Color::Muted))
                        .child(Label::new(format!("Queued · {}", self.queued.len())).size(LabelSize::Small).color(Color::Muted)),
                )
                .children(rows)
                .into_any_element(),
        )
    }

    /// Diff comments waiting for the next message, as removable chips.
    pub(super) fn render_review_comments(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.review_comments.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let chips = self.review_comments.iter().enumerate().map(|(index, comment)| {
            let file = comment.path.rsplit('/').next().unwrap_or(&comment.path);
            let text = format!("{file}:{} — {}", comment.line, crate::sessions::one_line(&comment.comment, 60));
            h_flex()
                .id(("review-comment", index))
                .max_w(px(320.))
                .h(px(26.))
                .pl(px(8.))
                .pr(px(2.))
                .gap(px(6.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .tooltip(Tooltip::text(format!("{}\n{}", comment.location(), comment.comment)))
                .child(Icon::new(IconName::MessageSquare).size(IconSize::XSmall).color(Color::Accent))
                .child(div().flex_1().min_w(px(0.)).child(Label::new(text).size(LabelSize::Small).truncate()))
                .child(
                    IconButton::new(("review-comment-remove", index), IconName::Close)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text("Remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if index < this.review_comments.len() {
                                this.review_comments.remove(index);
                                cx.notify();
                            }
                        })),
                )
        });
        Some(h_flex().flex_wrap().gap(px(6.)).children(chips).into_any_element())
    }

    /// `/goal clear` through pi, so the plugin forgets the goal too.
    fn clear_goal(&mut self, cx: &mut Context<Self>) {
        let mut command = json!({ "type": "prompt", "message": "/goal clear" });
        if self.running {
            command["streamingBehavior"] = json!("steer");
        }
        if self.send(command).is_ok() {
            self.goal.clear();
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_parse_and_skip_bad_items() {
        let tasks = parse_tasks(r#"[{"content":"Read","status":"completed"},{"status":"pending"},{"content":"Write"}]"#);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[1].status, "pending");
        assert!(parse_tasks("").is_empty());
    }
}

/// One plan usage window for the Overview: name, percent used, reset label.
pub struct LimitView {
    pub name: String,
    pub percent: f32,
    pub resets: Option<String>,
}

impl ChatView {
    /// (share of the context window used, tokens in context, window size).
    pub fn context_view(&self) -> Option<(f32, Option<u64>, Option<u64>)> {
        let stats = self.usage_stats.as_ref()?;
        Some((stats.context_fraction().unwrap_or(0.), stats.context_tokens, stats.context_window))
    }

    pub fn limits_view(&self) -> Vec<LimitView> {
        self.usage_extra
            .iter()
            .flat_map(|extra| extra.limits.iter())
            .map(|limit| LimitView {
                name: match limit.window_minutes {
                    10_080 => "Weekly".to_string(),
                    other => {
                        let name = super::usage::limit_name(other);
                        let mut chars = name.chars();
                        chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
                    }
                },
                percent: limit.used_percent,
                resets: limit.resets_at.map(|at| super::reset_label(at as i64)),
            })
            .collect()
    }

    /// (task, status) pairs from the pinned list.
    pub fn tasks_view(&self) -> Vec<(String, String)> {
        self.tasks.iter().map(|task| (task.content.clone(), task.status.clone())).collect()
    }

    pub fn compact_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compact(&super::Compact, window, cx);
    }
}
