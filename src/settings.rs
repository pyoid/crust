//! App settings, as in Zed: a JSON file (comments and trailing commas
//! allowed) is the source of truth. The app watches it and applies changes
//! as soon as it is saved, so a person, the Settings page or a pi agent can
//! all edit it. The Settings page rewrites only the value it changes and
//! keeps everything else, comments included.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use gpui::{App, Global, SharedString, Task};
use serde_json::Value;

use crate::platform;
use crate::ui::Theme;
use crate::ui::user_theme::{self, UserTheme};

pub const THEME_SYSTEM: &str = "system";
pub const THEME_DARK: &str = "Crust Dark";
pub const THEME_LIGHT: &str = "Crust Light";
const DEFAULT_BUFFER_FONT: &str = "JetBrains Mono NL";
/// Every Overview section, in the default order.
pub const PANEL_SECTIONS: [&str; 5] = ["workspace", "context", "usage", "tasks", "changes"];
/// Ships with macOS; used when the configured code font is missing.
const FALLBACK_BUFFER_FONT: &str = "Menlo";
const POLL_INTERVAL: Duration = Duration::from_secs(1);

const DEFAULT_FILE: &str = r#"// Crust settings.
//
// This file is the source of truth: the app applies changes as soon as it is
// saved, and the Settings page (⌘, or Ctrl+,) writes here too.
// Comments and trailing commas are allowed.
{
  // "system" follows the system light or dark mode, or pick a theme: "Crust Dark",
  // "Crust Light", "Ayu Dark", "Ayu Light", or the name of one of your themes (JSON files in the themes
  // folder next to this file; the Settings page can create one).
  "theme": "system",

  // Font of the interface. ".SystemUIFont" is the system font.
  "ui_font_family": ".SystemUIFont",

  // Text size of messages and answers, in pixels.
  "agent_font_size": 14,

  // Font and size of code blocks, tool output and inline code. JetBrains
  // Mono NL comes with the app; another font that is not installed falls
  // back to Menlo.
  "buffer_font_family": "JetBrains Mono NL",
  "buffer_font_size": 12,

  // What Crust adds to pi: "classic" (pi as it ships), "everyday" (plan
  // mode, /goal and a pinned task list) or "agentic" (everyday plus subagents).
  "pi_experience": "classic",
  // Agentic pi with a goal set: keep going on its own until the goal is met.
  "autopilot": false,

  // How much of a run the chat shows: "everything", "balanced" or "essentials".
  "verbosity": "balanced",

  // When pi asks before a tool runs: "full" (never), "auto" (a model decides),
  // "edits" (edits run, commands ask), "ask" (all changes ask) or "plan" (read only).
  "permission_mode": "full",
  // Model for auto mode as "provider/model"; empty uses the session's model.
  "auto_model": "",

  // Where a new chat in a git project starts: "local" (the project's own
  // checkout) or "worktree" (a new git worktree on its own branch).
  "new_chat_environment": "local",

  // Where "Open in" (Ctrl+E) opens a project: "zed", "cursor", "vscode",
  // "windsurf", "idea", "explorer" or "terminal". Empty: the first editor found.
  "open_in": "",
}
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: String,
    pub ui_font_family: SharedString,
    pub agent_font_size: f32,
    pub buffer_font_family: SharedString,
    pub buffer_font_size: f32,
    /// "classic", "everyday" or "agentic": what the agent plugin adds to pi.
    pub pi_experience: String,
    /// Agentic pi keeps going until the goal is met.
    pub autopilot: bool,
    /// "everything", "balanced" or "essentials": how much of a run the chat shows.
    pub verbosity: String,
    /// "full", "auto", "edits", "ask" or "plan": when pi asks before a tool runs.
    pub permission_mode: String,
    /// "provider/model" that judges tool calls in auto mode; empty: the session's model.
    pub auto_model: String,
    /// "local" or "worktree": where a new chat in a git project starts.
    pub new_chat_environment: String,
    /// Where "Open in" opens a project (see `hub::open_in`); empty: the first editor found.
    pub open_in: String,
    /// Overview panel sections, in order: workspace, context, usage, tasks, changes.
    pub panel_sections: Vec<String>,
    /// "provider/model" picked most recently, for new chats from home.
    pub last_model: String,
    /// Plugin settings: top-level `"<plugin id>.<key>"` values, checked
    /// against each plugin's declarations where they are used.
    pub plugin_values: serde_json::Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: THEME_SYSTEM.to_string(),
            ui_font_family: ".SystemUIFont".into(),
            agent_font_size: 14.,
            buffer_font_family: DEFAULT_BUFFER_FONT.into(),
            buffer_font_size: 12.,
            pi_experience: "classic".into(),
            autopilot: false,
            verbosity: "balanced".into(),
            permission_mode: "full".into(),
            auto_model: String::new(),
            new_chat_environment: "local".into(),
            open_in: String::new(),
            panel_sections: PANEL_SECTIONS.iter().map(|section| section.to_string()).collect(),
            last_model: String::new(),
            plugin_values: serde_json::Map::new(),
        }
    }
}

impl Global for Settings {}

impl Settings {
    pub fn get(cx: &App) -> &Settings {
        cx.global::<Settings>()
    }

    /// Unknown or invalid values fall back to defaults one by one, so a typo
    /// in one setting does not reset the others.
    fn from_json(value: &Value) -> Self {
        let defaults = Self::default();
        let text = |key: &str, fallback: SharedString| {
            value[key]
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map_or(fallback, |text| SharedString::from(text.to_string()))
        };
        let size = |key: &str, fallback: f32| {
            value[key]
                .as_f64()
                .map(|size| (size as f32).clamp(8., 32.))
                .unwrap_or(fallback)
        };
        Self {
            // Any name: custom themes are looked up when the theme is applied.
            theme: value["theme"]
                .as_str()
                .map(str::trim)
                .filter(|theme| !theme.is_empty())
                .map_or(defaults.theme, str::to_string),
            ui_font_family: text("ui_font_family", defaults.ui_font_family),
            agent_font_size: size("agent_font_size", defaults.agent_font_size),
            buffer_font_family: text("buffer_font_family", defaults.buffer_font_family),
            buffer_font_size: size("buffer_font_size", defaults.buffer_font_size),
            pi_experience: choice(value, "pi_experience", &["classic", "everyday", "agentic"], defaults.pi_experience),
            autopilot: value["autopilot"].as_bool().unwrap_or(defaults.autopilot),
            verbosity: choice(value, "verbosity", &["everything", "balanced", "essentials"], defaults.verbosity),
            permission_mode: choice(value, "permission_mode", &["full", "auto", "edits", "ask", "plan"], defaults.permission_mode),
            auto_model: value["auto_model"].as_str().unwrap_or_default().trim().to_string(),
            new_chat_environment: choice(value, "new_chat_environment", &["local", "worktree"], defaults.new_chat_environment),
            open_in: value["open_in"].as_str().unwrap_or_default().trim().to_string(),
            panel_sections: match value["panel_sections"].as_array() {
                Some(list) => list
                    .iter()
                    .filter_map(|item| item.as_str())
                    .filter(|item| PANEL_SECTIONS.contains(item))
                    .map(str::to_string)
                    .collect(),
                None => defaults.panel_sections,
            },
            last_model: value["last_model"].as_str().unwrap_or_default().trim().to_string(),
            plugin_values: value
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(key, _)| key.contains('.'))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        }
    }

    /// Line height for transcript text.
    pub fn agent_line_height(&self) -> f32 {
        (self.agent_font_size * 1.5).round()
    }

    pub fn buffer_line_height(&self) -> f32 {
        (self.buffer_font_size * 1.618).round()
    }
}

/// One of `allowed`, or the default.
fn choice(value: &Value, key: &str, allowed: &[&str], fallback: String) -> String {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| allowed.contains(text))
        .map_or(fallback, str::to_string)
}

/// The settings file and its watcher.
pub struct SettingsFile {
    pub path: PathBuf,
    /// Why the last saved version could not be read; the previous settings
    /// stay in effect meanwhile.
    pub error: Option<String>,
    modified: Option<SystemTime>,
    _watch: Task<()>,
}

impl Global for SettingsFile {}

/// Custom themes from the themes folder, read again when a file in it changes.
pub struct UserThemes {
    pub directory: PathBuf,
    pub themes: Vec<UserTheme>,
    /// Files that could not be read as themes.
    pub errors: Vec<String>,
    /// Why the theme in the settings is not shown (e.g. no such theme).
    pub theme_error: Option<String>,
    /// File names and modification times at the last read.
    stamp: Vec<(PathBuf, Option<SystemTime>)>,
}

impl Global for UserThemes {}

impl UserThemes {
    fn stamp(directory: &std::path::Path) -> Vec<(PathBuf, Option<SystemTime>)> {
        let mut stamp: Vec<_> = std::fs::read_dir(directory)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| {
                let modified = entry.metadata().and_then(|meta| meta.modified()).ok();
                (entry.path(), modified)
            })
            .collect();
        stamp.sort();
        stamp
    }

    /// Reads the folder again if anything in it changed; true when it did.
    fn refresh(&mut self) -> bool {
        let stamp = Self::stamp(&self.directory);
        if stamp == self.stamp {
            return false;
        }
        self.stamp = stamp;
        (self.themes, self.errors) = user_theme::load_dir(&self.directory);
        // Yours first, so a file with the same name replaces a built-in one.
        self.themes.extend(user_theme::bundled());
        for error in &self.errors {
            eprintln!("crust: theme not loaded: {error}");
        }
        true
    }
}

pub fn themes_directory() -> PathBuf {
    crate::sessions::app_data_directory()
        .unwrap_or_default()
        .join("themes")
}

/// Writes a new theme file from the template; returns its path and name.
pub fn create_theme_file() -> Result<(PathBuf, String), String> {
    let directory = themes_directory();
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let path = (1..)
        .map(|number| {
            directory.join(if number == 1 {
                "my-theme.json".to_string()
            } else {
                format!("my-theme-{number}.json")
            })
        })
        .find(|path| !path.exists())
        .unwrap_or_default();
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace("my-theme", "My Theme")
        .replace('-', " ");
    let text = user_theme::TEMPLATE.replace("\"My Theme\"", &format!("\"{name}\""));
    std::fs::write(&path, text).map_err(|error| error.to_string())?;
    Ok((path, name))
}

pub fn path() -> PathBuf {
    crate::sessions::app_data_directory()
        .unwrap_or_default()
        .join("settings.json")
}

/// JetBrains Mono NL ships inside the app (SIL Open Font License 1.1, see
/// `assets/fonts/OFL.txt`), so the default code font works on every Mac.
fn load_bundled_fonts(cx: &mut App) {
    let fonts = vec![
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-Regular.ttf").as_slice(),
        ),
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-Bold.ttf").as_slice(),
        ),
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-Italic.ttf").as_slice(),
        ),
        std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/JetBrainsMonoNL-BoldItalic.ttf").as_slice(),
        ),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("crust: could not load the bundled fonts: {error}");
    }
}

/// Loads (or creates) the settings file, applies it and starts watching it.
pub fn init(cx: &mut App) {
    load_bundled_fonts(cx);
    let path = path();
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = std::fs::write(&path, DEFAULT_FILE) {
            eprintln!("crust: could not create {}: {error}", path.display());
        }
    }
    cx.set_global(Settings::default());
    let watch = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            if cx.update(reload_if_changed).is_err() {
                return;
            }
        }
    });
    cx.set_global(SettingsFile {
        path,
        error: None,
        modified: None,
        _watch: watch,
    });
    let mut themes = UserThemes {
        directory: themes_directory(),
        // The built-ins, even when there is no themes folder to read.
        themes: user_theme::bundled(),
        errors: Vec::new(),
        theme_error: None,
        stamp: Vec::new(),
    };
    themes.refresh();
    cx.set_global(themes);
    reload_if_changed(cx);
    apply_theme(cx);
}

fn reload_if_changed(cx: &mut App) {
    // A changed theme file shows at once when it is the theme in use.
    if cx.global_mut::<UserThemes>().refresh() {
        apply_theme(cx);
    }
    let file = cx.global::<SettingsFile>();
    let modified = std::fs::metadata(&file.path)
        .and_then(|metadata| metadata.modified())
        .ok();
    if modified.is_some() && modified == file.modified {
        return;
    }
    let path = file.path.clone();
    let parsed = std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| parse(&text));
    let file = cx.global_mut::<SettingsFile>();
    file.modified = modified;
    match parsed {
        Ok(mut settings) => {
            file.error = None;
            // A code font that is not installed would fall back to a
            // proportional font; use Menlo instead.
            let installed = cx
                .text_system()
                .all_font_names()
                .iter()
                .any(|name| *name == settings.buffer_font_family.as_ref());
            if !installed {
                eprintln!(
                    "crust: code font \"{}\" is not installed; using {FALLBACK_BUFFER_FONT}",
                    settings.buffer_font_family
                );
                settings.buffer_font_family = FALLBACK_BUFFER_FONT.into();
            }
            let theme_changed = Settings::get(cx).theme != settings.theme;
            if *Settings::get(cx) != settings {
                cx.set_global(settings);
                if theme_changed {
                    apply_theme(cx);
                }
            }
        }
        Err(error) => {
            eprintln!("crust: {}: {error}", path.display());
            file.error = Some(error);
        }
    }
    cx.refresh_windows();
}

/// Sets the theme global from the setting and the macOS appearance.
pub fn apply_theme(cx: &mut App) {
    apply_theme_for(cx.window_appearance(), cx);
}

/// Inside `observe_window_appearance` pass `window.appearance()`: asking the
/// platform again from that callback panics on X11 (its client is borrowed).
pub fn apply_theme_for(appearance: gpui::WindowAppearance, cx: &mut App) {
    let system_is_dark = matches!(
        appearance,
        gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
    );
    let name = Settings::get(cx).theme.clone();
    let mut theme_error = None;
    let theme = match name.as_str() {
        THEME_SYSTEM => Theme::crust(system_is_dark),
        // Also the names saved while the app was called Windowpane.
        THEME_DARK | "Windowpane Dark" => Theme::crust(true),
        THEME_LIGHT | "Windowpane Light" => Theme::crust(false),
        "Ayu Dark" => Theme::ayu(true),
        "Ayu Light" => Theme::ayu(false),
        name => match cx
            .global::<UserThemes>()
            .themes
            .iter()
            .find(|theme| theme.name.eq_ignore_ascii_case(name))
        {
            Some(theme) => theme.theme(),
            None => {
                theme_error = Some(format!(
                    "No theme \"{name}\" in the themes folder; following the system appearance."
                ));
                Theme::crust(system_is_dark)
            }
        },
    };
    cx.global_mut::<UserThemes>().theme_error = theme_error;
    platform::set_app_appearance(theme.is_dark());
    cx.set_global(theme);
    cx.refresh_windows();
}

/// Writes one setting into the file, keeping the rest of it as it is, and
/// applies it right away.
pub fn set(cx: &mut App, key: &str, value: Value) {
    let path = cx.global::<SettingsFile>().path.clone();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_FILE.to_string());
    let updated = set_top_level_value(&text, key, &value);
    if let Err(error) = std::fs::write(&path, updated) {
        cx.global_mut::<SettingsFile>().error = Some(format!("could not save: {error}"));
        cx.refresh_windows();
        return;
    }
    reload_if_changed(cx);
}

fn parse(text: &str) -> Result<Settings, String> {
    let value: Value =
        serde_json::from_str(&strip_jsonc(text)).map_err(|error| error.to_string())?;
    if !value.is_object() {
        return Err("the file must contain one JSON object".to_string());
    }
    Ok(Settings::from_json(&value))
}

/// JSON with comments and trailing commas → plain JSON. Positions of the
/// remaining characters are kept (comments become spaces), so parse errors
/// point at the right line.
pub fn strip_jsonc(text: &str) -> String {
    // Windows editors (and PowerShell) often save UTF-8 with a byte order
    // mark. Blank its three bytes rather than drop them, so positions hold.
    let blanked;
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => {
            blanked = format!("   {rest}");
            blanked.as_str()
        }
        None => text,
    };
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    let mut in_string = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            out.push(byte);
            if byte == b'\\' && index + 1 < bytes.len() {
                out.push(bytes[index + 1]);
                index += 2;
                continue;
            }
            in_string = byte != b'"';
            index += 1;
            continue;
        }
        match (byte, bytes.get(index + 1)) {
            (b'"', _) => {
                in_string = true;
                out.push(byte);
                index += 1;
            }
            (b'/', Some(b'/')) => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    out.push(b' ');
                    index += 1;
                }
            }
            (b'/', Some(b'*')) => {
                out.extend_from_slice(b"  ");
                index += 2;
                while index < bytes.len()
                    && !(bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/'))
                {
                    out.push(if bytes[index] == b'\n' { b'\n' } else { b' ' });
                    index += 1;
                }
                out.extend_from_slice(b"  ");
                index += 2;
            }
            (b',', _) => {
                // A trailing comma: the next meaningful character closes.
                let mut next = index + 1;
                while next < bytes.len() && bytes[next].is_ascii_whitespace() {
                    next += 1;
                }
                let closes = matches!(bytes.get(next), Some(b'}') | Some(b']'));
                out.push(if closes { b' ' } else { b',' });
                index += 1;
            }
            _ => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Replaces the value of a top-level `key` in a JSONC document, or adds the
/// key before the closing brace. Everything else stays byte for byte.
fn set_top_level_value(text: &str, key: &str, value: &Value) -> String {
    let rendered = value.to_string();
    if let Some(span) = top_level_value_span(text, key) {
        return format!("{}{rendered}{}", &text[..span.start], &text[span.end..]);
    }
    // Not present: insert before the last closing brace.
    let stripped = strip_jsonc(text);
    let Some(close) = stripped.rfind('}') else {
        return format!("{{\n  \"{key}\": {rendered}\n}}\n");
    };
    let before = stripped[..close].trim_end();
    let needs_comma = !before.ends_with('{') && !before.ends_with(',');
    let insert_at = before.len();
    format!(
        "{}{}\n  \"{key}\": {rendered},\n{}",
        &text[..insert_at],
        if needs_comma { "," } else { "" },
        &text[close..]
    )
}

/// Byte range of the value of a top-level key, found on the comment-free
/// copy (same positions as the original).
fn top_level_value_span(text: &str, key: &str) -> Option<std::ops::Range<usize>> {
    let stripped = strip_jsonc(text);
    let bytes = stripped.as_bytes();
    let mut depth = 0usize;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b'"' => {
                let start = index + 1;
                let end = string_end(bytes, start)?;
                let is_key = depth == 1 && {
                    let mut after = end + 1;
                    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
                        after += 1;
                    }
                    bytes.get(after) == Some(&b':')
                };
                if is_key && &stripped[start..end] == key {
                    let mut value_start = end + 1;
                    while bytes[value_start] != b':' {
                        value_start += 1;
                    }
                    value_start += 1;
                    while value_start < bytes.len() && bytes[value_start].is_ascii_whitespace() {
                        value_start += 1;
                    }
                    return Some(value_start..value_end(bytes, value_start)?);
                }
                index = end;
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn string_end(bytes: &[u8], mut index: usize) -> Option<usize> {
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index),
            _ => index += 1,
        }
    }
    None
}

/// End of a JSON value starting at `start` (string, number, literal, or a
/// nested object or array).
fn value_end(bytes: &[u8], start: usize) -> Option<usize> {
    match bytes.get(start)? {
        b'"' => string_end(bytes, start + 1).map(|end| end + 1),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut index = start;
            while index < bytes.len() {
                match bytes[index] {
                    b'"' => index = string_end(bytes, index + 1)?,
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            None
        }
        _ => {
            let mut index = start;
            while index < bytes.len()
                && !matches!(
                    bytes[index],
                    b',' | b'}' | b']' | b'\n' | b' ' | b'\t' | b'\r'
                )
            {
                index += 1;
            }
            Some(index)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_file_parses_to_defaults() {
        assert_eq!(parse(DEFAULT_FILE), Ok(Settings::default()));
    }

    #[test]
    fn byte_order_mark_is_ignored() {
        let with_bom = format!("\u{feff}{DEFAULT_FILE}");
        assert_eq!(parse(&with_bom), Ok(Settings::default()));
        // Edits land in the right place, BOM and all.
        let updated = set_top_level_value(&with_bom, "verbosity", &json!("essentials"));
        assert!(updated.starts_with('\u{feff}'));
        assert_eq!(parse(&updated).unwrap().verbosity, "essentials");
        let added = set_top_level_value(&with_bom, "auto_model", &json!("a/b"));
        assert_eq!(parse(&added).unwrap().auto_model, "a/b");
        let worktree = set_top_level_value(&with_bom, "new_chat_environment", &json!("worktree"));
        assert_eq!(parse(&worktree).unwrap().new_chat_environment, "worktree");
        let unknown = set_top_level_value(&with_bom, "new_chat_environment", &json!("cloud"));
        assert_eq!(parse(&unknown).unwrap().new_chat_environment, "local");
        let autopilot = set_top_level_value(&with_bom, "autopilot", &json!(true));
        assert!(parse(&autopilot).unwrap().autopilot);
        let open_in = set_top_level_value(&with_bom, "open_in", &json!("cursor"));
        assert_eq!(parse(&open_in).unwrap().open_in, "cursor");
    }

    #[test]
    fn invalid_values_fall_back_one_by_one() {
        let settings =
            parse(r#"{ "theme": 7, "agent_font_size": 16, "buffer_font_size": "big" }"#).unwrap();
        assert_eq!(settings.theme, THEME_SYSTEM);
        assert_eq!(settings.agent_font_size, 16.);
        assert_eq!(settings.buffer_font_size, 12.);
        assert!(parse("{ broken").is_err());
    }

    #[test]
    fn setting_a_value_keeps_comments_and_other_keys() {
        let updated = set_top_level_value(DEFAULT_FILE, "theme", &json!(THEME_LIGHT));
        assert!(updated.contains(r#""theme": "Crust Light""#));
        assert!(updated.contains("// \"system\" follows the system"));
        assert_eq!(parse(&updated).unwrap().theme, THEME_LIGHT);

        let sized = set_top_level_value(&updated, "agent_font_size", &json!(16));
        assert_eq!(parse(&sized).unwrap().agent_font_size, 16.);
        assert_eq!(sized.len(), updated.len());
    }

    #[test]
    fn missing_keys_are_added_and_nested_keys_ignored() {
        let text = "{\n  // note\n  \"nested\": { \"theme\": \"x\" }\n}\n";
        let updated = set_top_level_value(text, "theme", &json!("Ayu Dark"));
        let value: Value = serde_json::from_str(&strip_jsonc(&updated)).unwrap();
        assert_eq!(value["theme"], "Ayu Dark");
        assert_eq!(value["nested"]["theme"], "x");
        assert!(updated.contains("// note"));
    }
}
