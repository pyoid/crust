//! Pi experience (Classic, Everyday, Agentic), verbosity and the auto-mode
//! model: shown in onboarding and at the top of Settings. The choices live in
//! settings.json, where the agent plugin reads them on every turn.

use gpui::{AnyElement, Context, FontWeight, div, px};
use serde_json::json;

use super::HubView;
use crate::settings::{self, Settings};
use crate::ui::prelude::*;

struct Experience {
    value: &'static str,
    name: &'static str,
    tagline: &'static str,
    icon: IconName,
    /// What shows up in the chat with this experience.
    shows: &'static [&'static str],
    /// A prompt that plays to its strengths.
    example: &'static str,
    cons: &'static [&'static str],
}

const EXPERIENCES: [Experience; 3] = [
    Experience {
        value: "classic",
        name: "Classic pi",
        tagline: "pi exactly as it ships",
        icon: IconName::Terminal,
        shows: &["Answers and tool steps, nothing else", "The smallest prompt and lowest cost", "Nothing between you and the model"],
        example: "Fix the failing test in src/parser.rs",
        cons: &["No plan card, goal or task list", "Long jobs are harder to follow"],
    },
    Experience {
        value: "everyday",
        name: "Everyday pi",
        tagline: "Plan first, then watch it get done",
        icon: IconName::ListChecks,
        shows: &[
            "A Build | Plan switch; a plan card to approve",
            "A live task list with progress above the chat",
            "/goal keeps pi on one outcome",
        ],
        example: "Plan adding dark mode to settings",
        cons: &["A slightly longer prompt", "A few more tool calls"],
    },
    Experience {
        value: "agentic",
        name: "Agentic pi",
        tagline: "Everyday, plus a team of subagents",
        icon: IconName::Users,
        shows: &[
            "Subagent cards working side by side",
            "Each subagent's session, one click away",
            "Autopilot: keeps going until the goal is met",
        ],
        example: "Use subagents to map the auth, billing and email code",
        cons: &["Uses more tokens and money", "Runs extra pi processes"],
    },
];

const VERBOSITY: [(&str, &str, &str); 3] = [
    ("everything", "Everything", "All thinking and tool output, open"),
    ("balanced", "Balanced", "One line per step, open any of them"),
    ("essentials", "Essentials", "Just the conversation"),
];

impl HubView {
    /// Three cards side by side with what each adds, its pros and cons.
    pub(super) fn render_experience_cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = Settings::get(cx).pi_experience.clone();
        let line = |icon: IconName, color: Color, text: &'static str| {
            h_flex()
                .items_start()
                .gap(px(8.))
                .child(div().pt(px(2.)).child(Icon::new(icon).size(IconSize::XSmall).color(color)))
                .child(div().flex_1().min_w(px(0.)).child(Label::new(text).size(LabelSize::Small)))
        };
        // A plain flex row stretches the cards to one height.
        div()
            .flex()
            .flex_row()
            .w_full()
            .gap(px(12.))
            .children(EXPERIENCES.iter().map(|experience| {
                let selected = experience.value == current;
                let value = experience.value;
                v_flex()
                    .id(value)
                    .flex_1()
                    .min_w(px(0.))
                    .p(px(16.))
                    .gap(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if selected { colors.text_accent } else { colors.border_variant })
                    .bg(colors.elevated_surface_background)
                    .cursor_pointer()
                    .hover(|style| style.border_color(if selected { colors.text_accent } else { colors.border }))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        settings::set(cx, "pi_experience", json!(value));
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .gap(px(10.))
                            .child(
                                div()
                                    .size(px(32.))
                                    .rounded(px(8.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(if selected { colors.text_accent.opacity(0.16) } else { colors.element_background })
                                    .child(Icon::new(experience.icon).size(IconSize::Medium).color(if selected {
                                        Color::Accent
                                    } else {
                                        Color::Default
                                    })),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(experience.name))
                                    .child(Label::new(experience.tagline).size(LabelSize::Small).color(Color::Muted)),
                            )
                            .when(selected, |this| this.child(Icon::new(IconName::Check).size(IconSize::Small).color(Color::Accent))),
                    )
                    .child(
                        v_flex()
                            .gap(px(6.))
                            .child(Label::new("What you'll see").size(LabelSize::XSmall).color(Color::Muted))
                            .children(experience.shows.iter().map(|text| line(IconName::Check, Color::Success, text))),
                    )
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .px(px(10.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .bg(colors.text.opacity(0.05))
                            .child(Label::new("Try").size(LabelSize::XSmall).color(Color::Muted))
                            .child(Label::new(format!("“{}”", experience.example)).size(LabelSize::Small).italic()),
                    )
                    // Pushes the trade-offs to the bottom, level across the cards.
                    .child(div().flex_1())
                    .child(div().h(px(1.)).bg(colors.border_variant))
                    .child(v_flex().gap(px(6.)).children(experience.cons.iter().map(|text| line(IconName::Dash, Color::Muted, text))))
            }))
            .into_any_element()
    }

    /// A segmented control for how much of a run the chat shows.
    pub(super) fn render_verbosity_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = Settings::get(cx).verbosity.clone();
        h_flex()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(px(12.))
            // A recessed track, so the raised selection stands out.
            .bg(colors.text.opacity(0.06))
            .children(VERBOSITY.iter().map(|(value, label, detail)| {
                let selected = *value == current;
                let value = *value;
                v_flex()
                    .id(value)
                    .flex_1()
                    // Wraps its detail instead of spilling out of the track when narrow.
                    .min_w(px(0.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if selected { colors.text_accent } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .when(selected, |this| this.bg(colors.text_accent.opacity(0.08)).shadow_sm())
                    .when(!selected, |this| this.hover(|style| style.bg(colors.element_hover)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        settings::set(cx, "verbosity", json!(value));
                        cx.notify();
                    }))
                    .child(Label::new(*label).weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }))
                    .child(Label::new(*detail).size(LabelSize::Small).color(Color::Muted))
            }))
            .into_any_element()
    }

    /// Which model judges tool calls in auto mode: this chat's, or one picked here.
    pub(super) fn render_auto_model_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = Settings::get(cx).auto_model.clone();
        let mut choices: Vec<(String, String)> = vec![(String::new(), "This chat's model".to_string())];
        choices.extend(
            self.providers
                .read(cx)
                .models()
                .iter()
                .map(|model| (format!("{}/{}", model.provider, model.id), model.name.clone())),
        );
        h_flex()
            .flex_wrap()
            .gap(px(6.))
            .children(choices.into_iter().enumerate().map(|(index, (value, label))| {
                let selected = value == current;
                h_flex()
                    .id(("auto-model", index))
                    .h(px(30.))
                    .px(px(12.))
                    .rounded_full()
                    .border_1()
                    .border_color(if selected { colors.text_accent } else { colors.border_variant })
                    .when(selected, |this| this.bg(colors.text_accent.opacity(0.12)))
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.element_hover))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        settings::set(cx, "auto_model", json!(value));
                        cx.notify();
                    }))
                    .child(Label::new(label).size(LabelSize::Small))
            }))
            .into_any_element()
    }
}
