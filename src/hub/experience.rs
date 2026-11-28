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
    adds: &'static [&'static str],
    pros: &'static [&'static str],
    cons: &'static [&'static str],
}

const EXPERIENCES: [Experience; 3] = [
    Experience {
        value: "classic",
        name: "Classic pi",
        tagline: "pi exactly as it ships",
        icon: IconName::Terminal,
        adds: &["The core loop, nothing added"],
        pros: &["Smallest prompt, lowest cost", "Fast and predictable", "Nothing between you and the model"],
        cons: &["No plan mode or task list", "Long jobs are harder to follow"],
    },
    Experience {
        value: "everyday",
        name: "Everyday pi",
        tagline: "Plan, set goals, see progress",
        icon: IconName::ListChecks,
        adds: &["Plan mode, /plan or Shift+Tab", "Standing goals with /goal", "A task list pinned under the chat"],
        pros: &["See what pi is doing at a glance", "Plan safely before anything changes", "Keeps going until the goal is met"],
        cons: &["A slightly longer prompt", "A few more tool calls"],
    },
    Experience {
        value: "agentic",
        name: "Agentic pi",
        tagline: "Everyday, plus subagents",
        icon: IconName::Users,
        adds: &["Everything in Everyday", "Subagents that work in parallel", "Fresh context for each subagent"],
        pros: &["Big tasks finish sooner", "Keeps the main chat's context lean", "Great for research across a codebase"],
        cons: &["Uses more tokens and money", "Runs extra pi processes", "Less predictable"],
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
                                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(experience.name))
                                    .child(Label::new(experience.tagline).size(LabelSize::Small).color(Color::Muted)),
                            )
                            .when(selected, |this| this.child(Icon::new(IconName::Check).size(IconSize::Small).color(Color::Accent))),
                    )
                    .child(v_flex().gap(px(6.)).children(experience.adds.iter().map(|text| line(IconName::Plus, Color::Accent, text))))
                    .child(div().h(px(1.)).bg(colors.border_variant))
                    .child(v_flex().gap(px(6.)).children(experience.pros.iter().map(|text| line(IconName::Check, Color::Success, text))))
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
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(selected, |this| this.bg(colors.elevated_surface_background).shadow_sm())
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

    /// The optional last onboarding step: what each gateway needs.
    pub(super) fn render_gateway_cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let platforms = [
            (IconName::LogoTelegram, "Telegram", "Make a bot with @BotFather and paste its token."),
            (IconName::LogoDiscord, "Discord", "Create a bot in the developer portal, turn on Message Content, paste its token."),
            (IconName::LogoSlack, "Slack", "Create an app with Socket Mode, then paste its app and bot tokens."),
        ];
        // A plain flex row stretches the cards to one height.
        div()
            .flex()
            .flex_row()
            .w_full()
            .gap(px(12.))
            .children(platforms.into_iter().map(|(icon, name, how)| {
                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .p(px(16.))
                    .gap(px(10.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(colors.border_variant)
                    .bg(colors.elevated_surface_background)
                    .child(Icon::new(icon).size(IconSize::Large))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(Label::new(how).size(LabelSize::Small).color(Color::Muted))
            }))
            .into_any_element()
    }
}
