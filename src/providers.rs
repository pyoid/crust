//! Providers page: sign in with a subscription, add API keys and
//! OpenAI-compatible endpoints, and see plan usage. Everything goes through
//! pi's own auth (`extensions/pi-auth-bridge.mjs` drives pi's ModelRuntime),
//! so the terminal and the app share one `auth.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla,
    SharedString, Task, Window, div, px, relative,
};
use serde_json::{Value, json};

use crate::jsonl::{JsonlMessage, JsonlProcess};
use crate::pi::{self, Installation};
use crate::text_input::TextInput;
use crate::ui::AnimationTicker;
use crate::ui::prelude::*;

/// How often plan usage is read again while the app runs.
const USAGE_EVERY_MINUTES: u32 = 5;

pub enum ProvidersEvent {
    Close,
    ModelsChanged,
}

#[derive(Clone, Debug)]
pub struct Provider {
    pub id: String,
    pub name: String,
    api_key: bool,
    oauth: Option<(String, bool)>,
    configured: bool,
    source: Option<String>,
    stored: Option<String>,
    models: u64,
}

#[derive(Clone, Debug)]
pub struct UsageWindow {
    pub label: SharedString,
    window_minutes: Option<u64>,
    pub used_percent: f32,
    resets_at: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct ProviderUsage {
    pub provider: String,
    plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    credits: Option<(f64, Option<f64>)>,
    error: Option<String>,
}

enum Pending {
    List,
    ClaudeCode,
    Usage,
    Login,
    Logout(String),
    SetKey(String),
    AddEndpoint,
}

struct ClaudeLogin {
    /// Dropping it ends `claude auth login`.
    _process: JsonlProcess,
    url: Option<String>,
    wants_code: bool,
    code: Entity<TextInput>,
    status: Option<String>,
}

struct LoginState {
    id: u64,
    provider: String,
    title: String,
    progress: Option<String>,
    info: Option<String>,
    auth_url: Option<String>,
    device: Option<(String, String)>,
    prompt: Option<Value>,
    input: Entity<TextInput>,
    error: Option<String>,
}

pub struct ProvidersView {
    focus_handle: FocusHandle,
    executable: Option<PathBuf>,
    bridge: Option<JsonlProcess>,
    bridge_error: Option<String>,
    _pump: Task<()>,
    _ticker: Task<()>,
    next_id: u64,
    pending: HashMap<u64, Pending>,
    providers: Vec<Provider>,
    loaded: bool,
    /// Claude Pro/Max through Claude Code: (extension installed, claude CLI, signed in, email).
    #[allow(clippy::type_complexity)]
    claude: Option<(bool, Option<String>, Option<bool>, Option<String>)>,
    /// Claude Code's own `claude auth login`, shown as a panel.
    claude_login: Option<ClaudeLogin>,
    _claude_login_task: Task<()>,
    _claude_poll: Task<()>,
    claude_busy: bool,
    /// `pi install` while it runs, and the last line it printed.
    claude_install: Option<JsonlProcess>,
    claude_status: Option<String>,
    animation: AnimationTicker,
    _claude_task: Task<()>,
    show_more: bool,
    scroll: gpui::ScrollHandle,
    /// Models pi can use right now, extensions' included.
    models: Vec<PickerModel>,
    _models_task: Task<()>,
    /// Shown inside onboarding: no page header, usage or endpoint form.
    embedded: bool,
    usage: Vec<ProviderUsage>,
    usage_loading: bool,
    login: Option<LoginState>,
    focus_input: bool,
    key_editor: Option<(String, Entity<TextInput>)>,
    filter: Entity<TextInput>,
    endpoint_id: Entity<TextInput>,
    endpoint_url: Entity<TextInput>,
    endpoint_key: Entity<TextInput>,
    endpoint_busy: bool,
    notice: Option<(String, Color)>,
}

impl EventEmitter<ProvidersEvent> for ProvidersView {}

impl Focusable for ProvidersView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ProvidersView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &'static str, cx: &mut Context<Self>| {
            cx.new(|cx| TextInput::single_line(placeholder, cx))
        };
        let endpoint_key = field("API key (optional)", cx);
        endpoint_key.update(cx, |input, cx| input.set_masked(true, cx));
        let filter = field("Search every provider for an API key", cx);
        cx.observe(&filter, |_, _, cx| cx.notify()).detach();
        // A minute tick keeps countdowns fresh and re-reads usage now and then.
        let ticker = cx.spawn(async move |this, cx| {
            let mut minute = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                minute += 1;
                let refresh = minute.is_multiple_of(USAGE_EVERY_MINUTES);
                if this
                    .update(cx, |this, cx| {
                        if refresh {
                            this.request_usage(cx);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            focus_handle: cx.focus_handle(),
            executable: None,
            bridge: None,
            bridge_error: None,
            _pump: Task::ready(()),
            _ticker: ticker,
            next_id: 1,
            pending: HashMap::new(),
            providers: Vec::new(),
            loaded: false,
            claude: None,
            claude_login: None,
            _claude_login_task: Task::ready(()),
            _claude_poll: Task::ready(()),
            claude_busy: false,
            claude_install: None,
            claude_status: None,
            animation: AnimationTicker::default(),
            _claude_task: Task::ready(()),
            show_more: false,
            scroll: gpui::ScrollHandle::new(),
            models: Vec::new(),
            _models_task: Task::ready(()),
            embedded: false,
            usage: Vec::new(),
            usage_loading: false,
            login: None,
            focus_input: false,
            key_editor: None,
            filter,
            endpoint_id: field("ID, e.g. ollama", cx),
            endpoint_url: field("Base URL, e.g. http://localhost:11434/v1", cx),
            endpoint_key,
            endpoint_busy: false,
            notice: None,
        }
    }

    /// Starts the bridge for this pi, once. Cheap to call on every render.
    pub fn ensure_started(&mut self, installation: &Installation, cx: &mut Context<Self>) {
        if self.executable.as_deref() == Some(installation.executable.as_path()) {
            return;
        }
        self.executable = Some(installation.executable.clone());
        let executable = installation.executable.clone();
        let spawn = cx.background_spawn(async move { spawn_bridge(&executable) });
        self._pump = cx.spawn(async move |this, cx| {
            let receiver = match spawn.await {
                Ok((process, receiver)) => {
                    let started = this.update(cx, |this, cx| {
                        this.bridge = Some(process);
                        this.bridge_error = None;
                        this.request("list", json!({}), Pending::List);
                        this.load_models(cx);
                        this.request("claudeCode", json!({}), Pending::ClaudeCode);
                        this.request_usage(cx);
                    });
                    if started.is_err() {
                        return;
                    }
                    receiver
                }
                Err(error) => {
                    this.update(cx, |this, cx| {
                        this.bridge_error = Some(error);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let mut receiver = receiver;
            while let Some(message) = receiver.next().await {
                if this
                    .update(cx, |this, cx| this.apply(message, cx))
                    .is_err()
                {
                    return;
                }
            }
        });
    }

    pub fn models(&self) -> &[PickerModel] {
        &self.models
    }

    /// Asks a short-lived pi for its models. Unlike pi's SDK runtime, a real
    /// pi loads installed extensions, so providers like claude-bridge appear.
    fn load_models(&mut self, cx: &mut Context<Self>) {
        let Some(executable) = self.executable.clone() else {
            return;
        };
        let mut command = crate::platform::command(&executable);
        command
            .args(["--mode", "rpc", "--no-session"])
            .current_dir(std::env::temp_dir())
            .env("PATH", pi::path_with_executable_dir(&executable));
        let Ok((process, mut receiver)) = JsonlProcess::spawn(&mut command) else {
            return;
        };
        if process.send(json!({ "type": "get_available_models" })).is_err() {
            return;
        }
        self._models_task = cx.spawn(async move |this, cx| {
            // Dropping the process (at the end of this task) stops that pi.
            let _process = process;
            while let Some(message) = receiver.next().await {
                match message {
                    JsonlMessage::Record(record) if record["command"] == "get_available_models" => {
                        let models = picker_models(record["data"]["models"].as_array().map(Vec::as_slice).unwrap_or_default());
                        this.update(cx, |this, cx| {
                            this.models = models;
                            cx.emit(ProvidersEvent::ModelsChanged);
                            cx.notify();
                        })
                        .ok();
                        break;
                    }
                    JsonlMessage::Exited { .. } => break,
                    _ => {}
                }
            }
        });
    }

    /// Whether pi's provider list has arrived (so "nothing connected" is known).
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Whether any provider can be used: a sign-in, a key or an environment variable.
    pub fn has_connection(&self) -> bool {
        self.providers.iter().any(|provider| provider.configured)
            || self.claude.as_ref().is_some_and(|claude| claude.2 == Some(true))
    }

    pub fn provider_name_for(&self, id: &str) -> String {
        self.provider_name(id)
    }

    pub fn set_embedded(&mut self, embedded: bool, cx: &mut Context<Self>) {
        self.embedded = embedded;
        cx.notify();
    }

    /// The fullest usage window across providers, for the sidebar chip.
    pub fn headline(&self) -> Option<(SharedString, f32)> {
        self.usage
            .iter()
            .flat_map(|usage| {
                usage
                    .windows
                    .iter()
                    .map(move |window| (short_name(&usage.provider), window.used_percent))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn request(&mut self, method: &str, mut params: Value, pending: Pending) -> Option<u64> {
        let bridge = self.bridge.as_ref()?;
        let id = self.next_id;
        self.next_id += 1;
        params["id"] = json!(id);
        params["method"] = json!(method);
        if bridge.send(params).is_err() {
            return None;
        }
        self.pending.insert(id, pending);
        Some(id)
    }

    pub fn request_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage_loading {
            return;
        }
        if self.request("usage", json!({}), Pending::Usage).is_some() {
            self.usage_loading = true;
            cx.notify();
        }
    }

    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        self.request("list", json!({}), Pending::List);
        self.load_models(cx);
        self.request("claudeCode", json!({}), Pending::ClaudeCode);
        self.request_usage(cx);
    }

    fn apply(&mut self, message: JsonlMessage, cx: &mut Context<Self>) {
        match message {
            JsonlMessage::Record(record) => {
                if let Some(event) = record["event"].as_str() {
                    self.apply_event(event, &record, cx);
                } else if let Some(id) = record["id"].as_u64() {
                    let error = record["error"].as_str().map(str::to_string);
                    if let Some(pending) = self.pending.remove(&id) {
                        self.apply_reply(id, pending, &record["result"], error, cx);
                    }
                }
            }
            JsonlMessage::Malformed(_) => {}
            JsonlMessage::Exited { stderr_tail, .. } => {
                self.bridge = None;
                self.pending.clear();
                self.usage_loading = false;
                self.login = None;
                // Let `ensure_started` try again on the next render.
                self.executable = None;
                if self.bridge_error.is_none() {
                    let tail = stderr_tail.trim();
                    self.bridge_error = Some(if tail.is_empty() {
                        "The provider bridge stopped.".to_string()
                    } else {
                        tail.lines().last().unwrap_or(tail).to_string()
                    });
                }
            }
        }
        cx.notify();
    }

    fn apply_event(&mut self, event: &str, record: &Value, cx: &mut Context<Self>) {
        if event == "fatal" {
            self.bridge_error = record["error"].as_str().map(str::to_string);
            return;
        }
        let Some(login) = self
            .login
            .as_mut()
            .filter(|login| Some(login.id) == record["login"].as_u64())
        else {
            return;
        };
        match (event, record["type"].as_str().unwrap_or_default()) {
            ("auth", "auth_url") => {
                let url = record["url"].as_str().unwrap_or_default().to_string();
                // Open it right away, like `/login` in the terminal does.
                if url.starts_with("https://") {
                    cx.open_url(&url);
                }
                login.auth_url = Some(url);
                login.progress = Some("Waiting for you to finish in the browser".to_string());
            }
            ("auth", "device_code") => {
                login.device = Some((
                    record["userCode"].as_str().unwrap_or_default().to_string(),
                    record["verificationUri"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                ));
                login.progress = Some("Waiting for you to enter the code".to_string());
            }
            ("auth", "progress") => {
                login.progress = record["message"].as_str().map(str::to_string);
            }
            ("auth", "info") => {
                login.info = record["message"].as_str().map(str::to_string);
            }
            ("prompt", kind) => {
                let input = login.input.clone();
                let masked = kind == "secret";
                let placeholder = record["placeholder"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                input.update(cx, |input, cx| {
                    input.clear(cx);
                    input.set_masked(masked, cx);
                    input.set_placeholder(placeholder, cx);
                });
                login.prompt = Some(record.clone());
                self.focus_input = kind != "select";
            }
            _ => {}
        }
    }

    fn apply_reply(
        &mut self,
        id: u64,
        pending: Pending,
        result: &Value,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        match pending {
            Pending::List => {
                if let Some(list) = result.as_array() {
                    self.providers = list.iter().map(parse_provider).collect();
                    self.loaded = true;
                }
            }
            Pending::ClaudeCode => {
                if error.is_none() {
                    self.claude = Some((
                        result["installed"].as_bool().unwrap_or(false),
                        result["cli"].as_str().map(str::to_string),
                        result["signedIn"].as_bool(),
                        result["email"].as_str().map(str::to_string),
                    ));
                }
            }
            Pending::Usage => {
                self.usage_loading = false;
                if let Some(map) = result.as_object() {
                    let mut usage: Vec<ProviderUsage> = map
                        .iter()
                        .map(|(provider, value)| parse_usage(provider, value))
                        .collect();
                    usage.sort_by(|a, b| a.provider.cmp(&b.provider));
                    self.usage = usage;
                }
            }
            Pending::Login => {
                let Some(login) = self.login.as_mut().filter(|login| login.id == id) else {
                    return;
                };
                match error {
                    Some(error) if error.contains("abort") || error.contains("cancelled") => {
                        self.login = None;
                    }
                    Some(error) => {
                        login.error = Some(error);
                        login.prompt = None;
                        login.progress = None;
                    }
                    None => {
                        self.notice = Some((format!("Signed in to {}", login.title), Color::Success));
                        self.login = None;
                        self.refresh_all(cx);
                    }
                }
            }
            Pending::Logout(name) => {
                self.notice = Some(match error {
                    Some(error) => (error, Color::Error),
                    None => (format!("Signed out of {name}"), Color::Muted),
                });
                self.refresh_all(cx);
            }
            Pending::SetKey(name) => {
                self.notice = Some(match error {
                    Some(error) => (error, Color::Error),
                    None => {
                        self.key_editor = None;
                        (format!("Saved the {name} key"), Color::Success)
                    }
                });
                self.refresh_all(cx);
            }
            Pending::AddEndpoint => {
                self.endpoint_busy = false;
                self.notice = Some(match error {
                    Some(error) => (error, Color::Error),
                    None => {
                        for input in [&self.endpoint_id, &self.endpoint_url, &self.endpoint_key] {
                            input.update(cx, |input, cx| input.clear(cx));
                        }
                        (
                            format!(
                                "Added {} models. pi picks them up in new sessions.",
                                result["models"].as_u64().unwrap_or_default()
                            ),
                            Color::Success,
                        )
                    }
                });
                self.refresh_all(cx);
            }
        }
    }

    fn start_login(&mut self, provider: &Provider, cx: &mut Context<Self>) {
        self.cancel_login(cx);
        let title = provider
            .oauth
            .as_ref()
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| provider.name.clone());
        let input = cx.new(|cx| TextInput::single_line("", cx));
        let Some(id) = self.request(
            "login",
            json!({ "provider": provider.id, "type": "oauth" }),
            Pending::Login,
        ) else {
            self.notice = Some(("The provider bridge is not running.".into(), Color::Error));
            return;
        };
        self.login = Some(LoginState {
            id,
            provider: provider.id.clone(),
            title,
            progress: Some("Starting".to_string()),
            info: None,
            auth_url: None,
            device: None,
            prompt: None,
            input,
            error: None,
        });
        self.notice = None;
        cx.notify();
    }

    fn cancel_login(&mut self, cx: &mut Context<Self>) {
        if let (Some(login), Some(bridge)) = (self.login.take(), self.bridge.as_ref()) {
            bridge
                .send(json!({ "method": "cancel", "login": login.id }))
                .ok();
        }
        cx.notify();
    }

    fn answer(&mut self, value: String, cx: &mut Context<Self>) {
        let Some(login) = self.login.as_mut() else {
            return;
        };
        let Some(prompt) = login.prompt.take() else {
            return;
        };
        login.progress = Some("Working".to_string());
        if let Some(bridge) = &self.bridge {
            bridge
                .send(json!({ "method": "answer", "promptId": prompt["promptId"], "value": value }))
                .ok();
        }
        cx.notify();
    }

    fn submit_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(login) = &self.login else {
            return;
        };
        let text = login.input.read(cx).text().to_string();
        self.answer(text, cx);
    }

    fn save_key(&mut self, cx: &mut Context<Self>) {
        let Some((provider, input)) = &self.key_editor else {
            return;
        };
        let key = input.read(cx).text().trim().to_string();
        if key.is_empty() {
            return;
        }
        let name = self.provider_name(provider);
        let provider = provider.clone();
        self.request(
            "setKey",
            json!({ "provider": provider, "key": key }),
            Pending::SetKey(name),
        );
        cx.notify();
    }

    fn add_endpoint(&mut self, cx: &mut Context<Self>) {
        let id = self.endpoint_id.read(cx).text().trim().to_lowercase();
        let url = self.endpoint_url.read(cx).text().trim().to_string();
        let key = self.endpoint_key.read(cx).text().trim().to_string();
        if id.is_empty() || url.is_empty() {
            self.notice = Some(("An endpoint needs an ID and a base URL.".into(), Color::Warning));
            cx.notify();
            return;
        }
        if self
            .request(
                "addEndpoint",
                json!({ "provider": id, "baseUrl": url, "key": key }),
                Pending::AddEndpoint,
            )
            .is_some()
        {
            self.endpoint_busy = true;
        }
        cx.notify();
    }

    /// Installs pi-claude-bridge into pi, the way `pi install` does it,
    /// showing pi's output as it goes.
    fn install_claude_bridge(&mut self, cx: &mut Context<Self>) {
        let Some(executable) = self.executable.clone() else {
            return;
        };
        let mut command = crate::platform::command(&executable);
        command
            .args(["install", "npm:pi-claude-bridge"])
            .env("PATH", pi::path_with_executable_dir(&executable));
        let (process, mut receiver) = match JsonlProcess::spawn(&mut command) {
            Ok(spawned) => spawned,
            Err(error) => {
                self.notice = Some((format!("Could not run pi: {error}"), Color::Error));
                cx.notify();
                return;
            }
        };
        self.claude_install = Some(process);
        self.claude_busy = true;
        self.claude_status = Some("Starting pi install".to_string());
        cx.notify();
        self._claude_task = cx.spawn(async move |this, cx| {
            while let Some(message) = receiver.next().await {
                let keep_going = this
                    .update(cx, |this, cx| match message {
                        // pi install prints plain text, which the JSON reader hands over as is.
                        JsonlMessage::Malformed(line) => {
                            let line = line.trim();
                            if !line.is_empty() {
                                this.claude_status = Some(line.chars().take(80).collect());
                                cx.notify();
                            }
                            true
                        }
                        JsonlMessage::Record(_) => true,
                        JsonlMessage::Exited { status, stderr_tail } => {
                            this.finish_claude_install(
                                status.is_some_and(|status| status.success()),
                                stderr_tail,
                                cx,
                            );
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
    }

    fn finish_claude_install(&mut self, succeeded: bool, stderr: String, cx: &mut Context<Self>) {
        self.claude_busy = false;
        self.claude_install = None;
        self.claude_status = None;
        if succeeded {
            self.sign_in_claude(cx);
        } else {
            self.notice = Some((
                format!(
                    "Could not install pi-claude-bridge. {}",
                    stderr.trim().lines().last().unwrap_or("pi install failed")
                ),
                Color::Error,
            ));
        }
        self.refresh_all(cx);
    }

    /// Starts Claude Code's own `claude auth login` without a window and shows
    /// its steps in a panel: the sign-in link, a field for the code if Claude
    /// asks for one, and a check every two seconds that closes it when done.
    /// The login and its tokens stay with Claude Code.
    fn sign_in_claude(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.claude.as_ref().and_then(|(_, cli, _, _)| cli.clone()) else {
            self.notice = Some((
                "Claude Code is not installed yet. Press Connect to set it up.".to_string(),
                Color::Warning,
            ));
            cx.notify();
            return;
        };
        // Through a shell so Claude Code's messages on stderr arrive as lines too.
        let mut command = {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt as _;
                let mut command = crate::platform::command("cmd");
                command.raw_arg(format!("/C \"\"{cli}\" auth login --claudeai 2>&1\""));
                command
            }
            #[cfg(not(windows))]
            {
                let mut command = crate::platform::command("sh");
                command.args(["-c", "\"$0\" auth login --claudeai 2>&1", &cli]);
                command
            }
        };
        let (process, mut receiver) = match JsonlProcess::spawn(&mut command) {
            Ok(spawned) => spawned,
            Err(error) => {
                self.notice = Some((format!("Could not start Claude Code: {error}"), Color::Error));
                cx.notify();
                return;
            }
        };
        let code = cx.new(|cx| TextInput::single_line("Paste the code from the page", cx));
        self.claude_login = Some(ClaudeLogin {
            _process: process,
            url: None,
            wants_code: false,
            code,
            status: None,
        });
        self.notice = None;
        cx.notify();

        self._claude_login_task = cx.spawn(async move |this, cx| {
            while let Some(message) = receiver.next().await {
                let open = this
                    .update(cx, |this, cx| match message {
                        JsonlMessage::Malformed(line) => {
                            this.claude_login_line(&line, cx);
                            true
                        }
                        JsonlMessage::Record(_) => true,
                        JsonlMessage::Exited { .. } => {
                            // Finished or gave up; the status check decides which.
                            this.check_claude_login(cx);
                            false
                        }
                    })
                    .unwrap_or(false);
                if !open {
                    break;
                }
            }
        });
        self._claude_poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let still_open = this
                    .update(cx, |this, cx| {
                        this.check_claude_login(cx);
                        this.claude_login.is_some()
                    })
                    .unwrap_or(false);
                if !still_open {
                    break;
                }
            }
        });
    }

    fn claude_login_line(&mut self, line: &str, cx: &mut Context<Self>) {
        let Some(login) = self.claude_login.as_mut() else {
            return;
        };
        let line = strip_ansi(line);
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        if login.url.is_none()
            && let Some(start) = line.find("https://")
        {
            let url: String = line[start..]
                .chars()
                .take_while(|character| !character.is_whitespace())
                .collect();
            login.url = Some(url);
        }
        let lower = line.to_lowercase();
        if lower.contains("paste") || lower.contains("code") {
            login.wants_code = true;
        }
        if !line.contains("https://") {
            login.status = Some(line.chars().take(120).collect());
        }
        cx.notify();
    }

    /// Asks Claude Code whether it is signed in; closes the panel when it is.
    fn check_claude_login(&mut self, cx: &mut Context<Self>) {
        let Some(cli) = self.claude.as_ref().and_then(|(_, cli, _, _)| cli.clone()) else {
            return;
        };
        let status = cx.background_spawn(async move {
            crate::platform::command(&cli)
                .args(["auth", "status", "--json"])
                .output()
                .ok()
                .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok())
                .is_some_and(|status| status["loggedIn"].as_bool() == Some(true))
        });
        cx.spawn(async move |this, cx| {
            let signed_in = status.await;
            this.update(cx, |this, cx| {
                if signed_in && this.claude_login.take().is_some() {
                    this.notice = Some((
                        "Claude Code is connected. Pick a claude-bridge model in a new session.".to_string(),
                        Color::Success,
                    ));
                    this.refresh_all(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn submit_claude_code(&mut self, cx: &mut Context<Self>) {
        let Some(login) = self.claude_login.as_mut() else {
            return;
        };
        let code = login.code.read(cx).text().trim().to_string();
        if code.is_empty() {
            return;
        }
        if login._process.send_line(&code).is_ok() {
            login.status = Some("Checking the code".to_string());
            login.code.update(cx, |input, cx| input.clear(cx));
        }
        cx.notify();
    }

    fn render_claude_login(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let login = self.claude_login.as_ref()?;
        let colors = cx.theme().colors.clone();
        let step = |number: &'static str, title: &'static str, body: AnyElement| {
            h_flex()
                .items_start()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(22.))
                        .flex_none()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(colors.element_background)
                        .child(Label::new(number).size(LabelSize::XSmall).weight(FontWeight::SEMIBOLD)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(8.))
                        .child(Label::new(title).weight(FontWeight::MEDIUM))
                        .child(body),
                )
        };
        let open_step: AnyElement = match &login.url {
            Some(url) => {
                let url = url.clone();
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("claude-login-open", "Open sign-in page")
                            .style(ButtonStyle::Tinted(TintColor::Accent))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                    .into_any_element()
            }
            None => h_flex()
                .gap(px(8.))
                .child(Spinner::new().size(IconSize::XSmall))
                .child(LoadingLabel::new("Starting Claude Code").size(LabelSize::Small))
                .into_any_element(),
        };
        let code_step: AnyElement = if login.wants_code {
            h_flex()
                .gap(px(8.))
                .child(
                    text_field(&login.code, &colors)
                        .flex_1()
                        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                            this.submit_claude_code(cx)
                        })),
                )
                .child(
                    connect_button("claude-login-submit", "Submit", cx)
                        .on_click(cx.listener(|this, _, _, cx| this.submit_claude_code(cx))),
                )
                .into_any_element()
        } else {
            Label::new("Sign in with your Claude account and approve Claude Code.")
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element()
        };
        let card = v_flex()
            .id("claude-login")
            .w(px(440.))
            .p(px(24.))
            .gap(px(20.))
            .rounded(px(12.))
            .bg(crate::ui::overlay_background(&colors))
            .shadow_lg()
            .occlude()
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(avatar("claude-code", "Claude Code", cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Sign in to Claude Code"),
                            )
                            .child(
                                Label::new("Uses your Claude Pro or Max plan")
                                    .size(LabelSize::Small)
                                    .color(Color::Muted),
                            ),
                    )
                    .child(
                        IconButton::new("claude-login-close", IconName::Close)
                            .tooltip(Tooltip::text("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.claude_login = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(step("1", "Open the sign-in page", open_step))
            .child(step(
                "2",
                if login.wants_code { "Paste the code" } else { "Approve access" },
                code_step,
            ))
            .child(
                h_flex()
                    .pt(px(4.))
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .pt(px(14.))
                    .child(Spinner::new().size(IconSize::XSmall))
                    .child(
                        Label::new(
                            login
                                .status
                                .clone()
                                .unwrap_or_else(|| "Checking automatically".to_string()),
                        )
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .truncate(),
                    ),
            );
        let viewport = window.viewport_size();
        Some(
            gpui::deferred(
                gpui::anchored().position(gpui::point(px(0.), px(0.))).child(
                    div()
                        .id("claude-login-backdrop")
                        .w(viewport.width)
                        .h(viewport.height)
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui::black().opacity(0.4))
                        .occlude()
                        .child(card),
                ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn provider_name(&self, id: &str) -> String {
        // An extension's provider: pi's SDK runtime does not list it.
        if id == "claude-bridge" {
            return "Claude Code".to_string();
        }
        self.providers
            .iter()
            .find(|provider| provider.id == id)
            .map(|provider| provider.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    // ---- Rendering --------------------------------------------------------

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .gap(px(12.))
            .items_start()
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    // The same page header as Settings: title, then one muted line.
                    .child(
                        div()
                            .text_size(px(20.))
                            .line_height(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Providers"),
                    )
                    .child(
                        Label::new(
                            "Sign in with a subscription, add API keys or your own endpoint. This uses pi's own login, so the terminal and the app stay in sync.",
                        )
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                    ),
            )
            .child(
                IconButton::new("providers-refresh", IconName::Refresh)
                    .loading(self.usage_loading)
                    .tooltip(Tooltip::text("Refresh"))
                    .on_click(cx.listener(|this, _, _, cx| this.refresh_all(cx))),
            )
            .child(
                IconButton::new("providers-close", IconName::Close)
                    .tooltip(Tooltip::text("Close"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ProvidersEvent::Close))),
            )
            .into_any_element()
    }

    fn section(&self, title: &str, hint: Option<&str>, cx: &App) -> gpui::Div {
        let colors = &cx.theme().colors;
        v_flex()
            .gap(px(12.))
            .pt(px(32.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_baseline()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text)
                            .child(title.to_string()),
                    )
                    .children(hint.map(|hint| {
                        Label::new(hint.to_string())
                            .size(LabelSize::Small)
                            .color(Color::Placeholder)
                    })),
            )
    }

    fn card(&self, cx: &App) -> gpui::Div {
        let colors = &cx.theme().colors;
        v_flex()
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(8.))
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border_variant)
    }

    fn render_usage(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.usage.is_empty() {
            return None;
        }
        let now = now_ms();
        let cards = self.usage.iter().map(|usage| {
            let mut card = self
                .card(cx)
                .flex_basis(relative(0.48))
                .min_w(px(280.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(Icon::new(IconName::Gauge).size(IconSize::Small).color(Color::Muted))
                        .child(
                            Label::new(short_name(&usage.provider))
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .children(usage.plan.as_ref().map(|plan| pill(plan, cx)))
                        .child(div().flex_1())
                        .children(dashboard_url(&usage.provider).map(|url| {
                            IconButton::new(
                                SharedString::from(format!("usage-open-{}", usage.provider)),
                                IconName::Globe,
                            )
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text("Open the usage page"))
                            .on_click(move |_, _, cx| cx.open_url(url))
                        })),
                );
            for window in &usage.windows {
                card = card.child(meter(window, now, cx));
            }
            if let Some((used, limit)) = usage.credits {
                let text = match limit {
                    Some(limit) => format!("${used:.2} of ${limit:.2} spent"),
                    None => format!("${used:.2} spent, no limit on this key"),
                };
                card = card.child(Label::new(text).size(LabelSize::Small).color(Color::Muted));
            }
            if let Some(error) = &usage.error {
                card = card.child(
                    Label::new(format!("Could not read usage. {error}"))
                        .size(LabelSize::Small)
                        .color(Color::Warning),
                );
            }
            card.into_any_element()
        });
        Some(
            self.section("Usage", Some("read every few minutes, never spends quota"), cx)
                .child(h_flex().flex_wrap().items_start().gap(px(12.)).children(cards))
                .into_any_element(),
        )
    }

    fn label(&self, text: &str, cx: &App) -> AnyElement {
        div()
            .pt(px(24.))
            .pb(px(8.))
            .text_size(px(14.))
            .line_height(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().colors.text_muted)
            .child(text.to_string())
            .into_any_element()
    }

    fn list_card(&self, cx: &App) -> gpui::Div {
        let colors = &cx.theme().colors;
        v_flex()
            .rounded(px(8.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.elevated_surface_background)
            .overflow_hidden()
    }

    /// One account: avatar, name and line under it, the action at the end.
    #[allow(clippy::too_many_arguments)]
    fn account_row(
        &self,
        first: bool,
        id: &str,
        title: &str,
        subtitle: SharedString,
        extra: Option<AnyElement>,
        action: AnyElement,
        cx: &App,
    ) -> gpui::Div {
        let colors = &cx.theme().colors;
        h_flex()
            .h(px(56.))
            .px(px(16.))
            .gap(px(12.))
            .when(!first, |row| row.border_t_1().border_color(colors.border_variant))
            .child(avatar(id, title, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .child(Label::new(title.to_string()).weight(FontWeight::MEDIUM))
                    .child(Label::new(subtitle).size(LabelSize::Small).color(Color::Muted))
                    .children(extra),
            )
            .child(action)
    }

    fn render_claude_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let (installed, _, signed_in, email) = self.claude.clone().unwrap_or((false, None, None, None));
        if self.claude_busy {
            let status = self
                .claude_status
                .clone()
                .unwrap_or_else(|| "Installing".to_string());
            return self
                .account_row(
                    true,
                    "claude-code",
                    "Claude Code",
                    status.into(),
                    Some(progress_bar(cx)),
                    Label::new("Installing…")
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .into_any_element(),
                    cx,
                )
                .h(px(76.))
                .into_any_element();
        }
        let (subtitle, action): (&str, AnyElement) = if !installed {
            (
                "Your Claude Pro or Max plan",
                connect_button("claude-connect", "Connect", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.install_claude_bridge(cx)))
                    .into_any_element(),
            )
        } else if signed_in == Some(true) {
            let subtitle: SharedString = match email {
                Some(email) => format!("Connected as {email}").into(),
                None => "Connected. Pick a claude-bridge model in a new session".into(),
            };
            return self
                .account_row(true, "claude-code", "Claude Code", subtitle, None, connected(cx), cx)
                .into_any_element();
        } else {
            (
                "Your Claude Pro or Max plan",
                connect_button("claude-connect", "Connect", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.sign_in_claude(cx)))
                    .into_any_element(),
            )
        };
        self.account_row(true, "claude-code", "Claude Code", subtitle.into(), None, action, cx)
            .into_any_element()
    }

    fn render_accounts(&self, cx: &mut Context<Self>) -> AnyElement {
        const FEATURED: [&str; 3] = ["openai-codex", "github-copilot", "openrouter"];
        let mut oauth: Vec<&Provider> = self
            .providers
            .iter()
            .filter(|provider| provider.oauth.is_some())
            .collect();
        oauth.sort_by_key(|provider| {
            (
                FEATURED
                    .iter()
                    .position(|id| *id == provider.id)
                    .unwrap_or(FEATURED.len()),
                provider.name.clone(),
            )
        });
        let (featured, more): (Vec<&Provider>, Vec<&Provider>) = oauth
            .into_iter()
            .partition(|provider| FEATURED.contains(&provider.id.as_str()) || provider.stored.as_deref() == Some("oauth"));
        let shown: Vec<&Provider> = if self.show_more {
            featured.iter().chain(more.iter()).copied().collect()
        } else {
            featured
        };

        let mut card = self.list_card(cx).child(self.render_claude_row(cx));
        for provider in shown {
            let (title, subtitle) = account_names(provider);
            let signed_in = provider.stored.as_deref() == Some("oauth");
            let active = self
                .login
                .as_ref()
                .filter(|login| login.provider == provider.id);
            let id = provider.id.clone();
            let action: AnyElement = if active.is_some() {
                Button::new(SharedString::from(format!("cancel-{id}")), "Cancel")
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_login(cx)))
                    .into_any_element()
            } else if signed_in {
                let name = title.clone();
                h_flex()
                    .gap(px(4.))
                    .child(connected(cx))
                    .child(
                        IconButton::new(SharedString::from(format!("logout-{id}")), IconName::Close)
                            .tooltip(Tooltip::text("Sign out"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.request(
                                    "logout",
                                    json!({ "provider": id }),
                                    Pending::Logout(name.clone()),
                                );
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            } else {
                let provider = provider.clone();
                connect_button(&format!("login-{id}"), "Connect", cx)
                    .on_click(cx.listener(move |this, _, _, cx| this.start_login(&provider, cx)))
                    .into_any_element()
            };
            card = card.child(self.account_row(false, &provider.id, &title, subtitle.into(), None, action, cx));
            if let Some(login) = active {
                card = card.child(div().px(px(16.)).pb(px(16.)).child(self.render_login(login, cx)));
            }
        }
        if !more.is_empty() {
            let colors = cx.theme().colors.clone();
            let label = if self.show_more {
                "Show fewer".to_string()
            } else {
                format!("{} more sign-in options", more.len())
            };
            card = card.child(
                h_flex()
                    .id("accounts-more")
                    .h(px(44.))
                    .px(px(16.))
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.ghost_element_hover))
                    .child(
                        Icon::new(if self.show_more {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(IconSize::XSmall)
                        .color(Color::Muted),
                    )
                    .child(Label::new(label).size(LabelSize::Small).color(Color::Muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_more = !this.show_more;
                        cx.notify();
                    })),
            );
        }
        v_flex()
            .child(self.label("Sign in", cx))
            .child(card)
            .into_any_element()
    }

    fn render_login(&self, login: &LoginState, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let mut sheet = v_flex()
            .gap(px(12.))
            .pt(px(14.))
            .border_t_1()
            .border_color(colors.border_variant);

        if let Some(error) = &login.error {
            return sheet
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(Icon::new(IconName::Warning).size(IconSize::Small).color(Color::Error))
                        .child(Label::new(error.clone()).size(LabelSize::Small)),
                )
                .into_any_element();
        }

        if let Some((code, uri)) = &login.device {
            let copy = code.clone();
            let open = uri.clone();
            sheet = sheet.child(
                v_flex()
                    .gap(px(10.))
                    .items_center()
                    .py(px(8.))
                    .child(Label::new("Enter this code").size(LabelSize::Small).color(Color::Muted))
                    .child(
                        div()
                            .px(px(18.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .bg(colors.element_background)
                            .font_family("Geist Mono")
                            .text_size(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(code.clone()),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                Button::new("device-copy", "Copy code")
                                    .icon(IconName::Copy)
                                    .style(ButtonStyle::Outlined)
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            copy.clone(),
                                        ))
                                    }),
                            )
                            .child(
                                Button::new("device-open", "Open sign-in page")
                                    .icon(IconName::Globe)
                                    .style(ButtonStyle::Tinted(TintColor::Accent))
                                    .on_click(move |_, _, cx| cx.open_url(&open)),
                            ),
                    ),
            );
        }

        if let Some(url) = &login.auth_url {
            let open = url.clone();
            let copy = url.clone();
            sheet = sheet.child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("auth-open", "Open sign-in page again")
                            .icon(IconName::Globe)
                            .style(ButtonStyle::Outlined)
                            .on_click(move |_, _, cx| cx.open_url(&open)),
                    )
                    .child(
                        Button::new("auth-copy", "Copy link")
                            .icon(IconName::Copy)
                            .style(ButtonStyle::Subtle)
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()))
                            }),
                    ),
            );
        }

        if let Some(info) = &login.info {
            sheet = sheet.child(Label::new(info.clone()).size(LabelSize::Small).color(Color::Muted));
        }

        if let Some(prompt) = &login.prompt {
            let message = prompt["message"].as_str().unwrap_or_default().to_string();
            sheet = sheet.child(Label::new(message).size(LabelSize::Small));
            if prompt["type"] == "select" {
                let options = prompt["options"].as_array().cloned().unwrap_or_default();
                sheet = sheet.child(v_flex().gap(px(6.)).children(options.into_iter().enumerate().map(
                    |(index, option)| {
                        let value = option["id"].as_str().unwrap_or_default().to_string();
                        let label = option["label"].as_str().unwrap_or_default().to_string();
                        h_flex()
                            .id(SharedString::from(format!("login-option-{index}")))
                            .gap(px(10.))
                            .px(px(12.))
                            .py(px(10.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(colors.border_variant)
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.element_hover))
                            .child(
                                div()
                                    .size(px(20.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(colors.element_background)
                                    .child(
                                        Label::new(format!("{}", index + 1))
                                            .size(LabelSize::XSmall)
                                            .color(Color::Muted),
                                    ),
                            )
                            .child(Label::new(label).size(LabelSize::Small))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.answer(value.clone(), cx)
                            }))
                    },
                )));
            } else {
                sheet = sheet.child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            text_field(&login.input, &colors)
                                .flex_1()
                                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                                    this.submit_prompt(cx)
                                })),
                        )
                        .child(
                            Button::new("prompt-continue", "Continue")
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| this.submit_prompt(cx))),
                        ),
                );
            }
        } else if let Some(progress) = &login.progress {
            sheet = sheet.child(
                h_flex()
                    .gap(px(8.))
                    .child(Spinner::new().size(IconSize::XSmall))
                    .child(LoadingLabel::new(progress.clone()).size(LabelSize::Small)),
            );
        }
        sheet.into_any_element()
    }

    fn render_api_keys(&self, cx: &mut Context<Self>) -> AnyElement {
        const POPULAR: [&str; 6] = ["anthropic", "openai", "google", "openrouter", "deepseek", "xai"];
        let colors = cx.theme().colors.clone();
        let query = self.filter.read(cx).text().trim().to_lowercase();
        let mut matches: Vec<&Provider> = self
            .providers
            .iter()
            .filter(|provider| provider.api_key)
            .filter(|provider| {
                if query.is_empty() {
                    provider.configured || POPULAR.contains(&provider.id.as_str())
                } else {
                    provider.name.to_lowercase().contains(&query) || provider.id.contains(&query)
                }
            })
            .collect();
        matches.sort_by_key(|provider| (!provider.configured, provider.name.clone()));

        let mut card = self.list_card(cx).child(
            h_flex()
                .h(px(48.))
                .px(px(16.))
                .gap(px(10.))
                .child(Icon::new(IconName::Search).size(IconSize::Small).color(Color::Muted))
                // A definite height, or the input lays out at its min-content width.
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .child(div().w_full().min_w(px(0.)).child(self.filter.clone())),
                ),
        );
        for provider in matches {
            let id = provider.id.clone();
            let has_key = provider.stored.as_deref() == Some("api_key");
            let editing = self
                .key_editor
                .as_ref()
                .filter(|(editing, _)| *editing == provider.id);
            let subtitle: SharedString = if has_key {
                "Key saved".into()
            } else if provider.configured {
                match &provider.source {
                    Some(source) => format!("From {source}").into(),
                    None => "Configured".into(),
                }
            } else {
                format!("{} models", provider.models).into()
            };
            let mut action = h_flex().gap(px(4.));
            if editing.is_none() {
                let edit_id = id.clone();
                action = action.child(
                    Button::new(
                        SharedString::from(format!("key-{id}")),
                        if has_key { "Replace" } else { "Add key" },
                    )
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let input = cx.new(|cx| {
                            let mut input = TextInput::single_line("Paste the API key", cx);
                            input.set_masked(true, cx);
                            input
                        });
                        this.key_editor = Some((edit_id.clone(), input));
                        this.focus_input = true;
                        cx.notify();
                    })),
                );
            }
            if has_key {
                let name = provider.name.clone();
                let remove_id = id.clone();
                action = action.child(
                    IconButton::new(SharedString::from(format!("key-remove-{id}")), IconName::Trash)
                        .tooltip(Tooltip::text("Remove the saved key"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request(
                                "logout",
                                json!({ "provider": remove_id }),
                                Pending::Logout(name.clone()),
                            );
                            cx.notify();
                        })),
                );
            }
            card = card.child(self.account_row(
                false,
                &provider.id,
                &provider.name,
                subtitle,
                None,
                action.into_any_element(),
                cx,
            ));
            if let Some((_, input)) = editing {
                card = card.child(
                    h_flex()
                        .px(px(16.))
                        .pb(px(14.))
                        .gap(px(8.))
                        .child(
                            text_field(input, &colors)
                                .flex_1()
                                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                                    this.save_key(cx)
                                })),
                        )
                        .child(
                            connect_button("key-save", "Save", cx)
                                .on_click(cx.listener(|this, _, _, cx| this.save_key(cx))),
                        )
                        .child(
                            Button::new("key-cancel", "Cancel")
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.key_editor = None;
                                    cx.notify();
                                })),
                        ),
                );
            }
        }
        v_flex()
            .child(self.label("API key", cx))
            .child(card)
            .into_any_element()
    }

    fn render_endpoint(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let presets: [(&str, &str, &str); 3] = [
            // Ollama, LM Studio, llama.cpp.
            ("Ollama", "ollama", "http://localhost:11434/v1"),
            ("LM Studio", "lmstudio", "http://localhost:1234/v1"),
            ("llama.cpp", "llamacpp", "http://localhost:8080/v1"),
        ];
        v_flex()
            .child(self.label("Local model or custom endpoint", cx))
            .child(
                self.list_card(cx)
                    .p(px(16.))
                    .gap(px(12.))
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(Label::new("Presets").size(LabelSize::Small).color(Color::Muted))
                            .children(presets.into_iter().map(|(label, id, url)| {
                                Button::new(SharedString::from(format!("preset-{id}")), label)
                                    .style(ButtonStyle::Outlined)
                                    .size(ButtonSize::Compact)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.endpoint_id.update(cx, |input, cx| input.set_text(id, cx));
                                        this.endpoint_url.update(cx, |input, cx| input.set_text(url, cx));
                                    }))
                            })),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(text_field(&self.endpoint_id, &colors).w(px(160.)))
                            .child(text_field(&self.endpoint_url, &colors).flex_1()),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(text_field(&self.endpoint_key, &colors).flex_1())
                            .child(
                                Button::new("endpoint-add", "Find models and add")
                                    .icon(IconName::Plus)
                                    .loading(self.endpoint_busy)
                                    .style(ButtonStyle::Tinted(TintColor::Accent))
                                    .on_click(cx.listener(|this, _, _, cx| this.add_endpoint(cx))),
                            ),
                    )
                    .child(
                        Label::new("The app lists the endpoint's models and writes them to pi's models.json.")
                            .size(LabelSize::Small)
                            .color(Color::Placeholder),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ProvidersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_input) {
            let input = self
                .login
                .as_ref()
                .map(|login| login.input.clone())
                .or_else(|| self.key_editor.as_ref().map(|(_, input)| input.clone()));
            if let Some(input) = input {
                window.focus(&input.focus_handle(cx));
            }
        }
        self.animation.set_active(self.claude_busy, cx);
        let colors = cx.theme().colors.clone();
        let body: Vec<AnyElement> = if let Some(error) = &self.bridge_error {
            vec![
                self.section("Could not reach pi's login", None, cx)
                    .child(Label::new(error.clone()).color(Color::Muted))
                    .into_any_element(),
            ]
        } else if !self.loaded {
            vec![
                h_flex()
                    .pt(px(32.))
                    .gap(px(8.))
                    .child(Spinner::new().size(IconSize::Small))
                    .child(LoadingLabel::new("Asking pi for its providers").color(Color::Muted))
                    .into_any_element(),
            ]
        } else {
            let mut body = Vec::new();
            if !self.embedded {
                body.extend(self.render_usage(cx));
            }
            body.push(self.render_accounts(cx));
            body.push(self.render_api_keys(cx));
            body.push(self.render_endpoint(cx));
            body
        };
        let overlay = self.render_claude_login(window, cx);
        let page = div()
            .id("providers-page")
            .track_focus(&self.focus_handle)
            .relative()
            .w_full()
            // Embedded in onboarding, the step scrolls as one page and this
            // sizes to its content (a full height there would never end).
            .when(!self.embedded, |this| {
                this.flex_1()
                    .min_h(px(0.))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(crate::ui::scrollbar(&self.scroll, cx))
            })
            .bg(colors.editor_background)
            .child(
                v_flex()
                    // Embedded in onboarding it lines up with the step's heading.
                    .when(!self.embedded, |this| this.mx_auto().px(px(24.)).max_w(px(720.)))
                    .w_full()
                    .py(px(if self.embedded { 0. } else { 32. }))
                    .pb(px(32.))
                    .when(!self.embedded, |this| this.child(self.render_header(cx)))
                    .children(self.notice.as_ref().map(|(text, color)| {
                        div().pt(px(16.)).child(
                            h_flex()
                                .gap(px(8.))
                                .px(px(14.))
                                .py(px(10.))
                                .rounded(px(8.))
                                .bg(colors.element_background)
                                .child(Indicator::dot(*color))
                                .child(Label::new(text.clone()).size(LabelSize::Small)),
                        )
                    }))
                    .children(body),
            );
        // The sign-in panel sits over the page, outside its scroll area.
        div()
            .relative()
            .w_full()
            .when(!self.embedded, |this| this.flex_1().min_h(px(0.)).size_full())
            .child(page)
            .children(overlay)
    }
}

/// Claude Code's output can carry terminal colors; keep the text.
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\u{1b}' {
            // ESC [ parameters, then one final byte in @..~
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(character);
    }
    out
}

// ---- Pieces -------------------------------------------------------------

fn text_field(input: &Entity<TextInput>, colors: &crate::ui::ThemeColors) -> gpui::Div {
    div()
        .h(px(32.))
        // The input pads its own text.
        .px(px(4.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.editor_background)
        .child(div().w_full().min_w(px(0.)).child(input.clone()))
}

/// The provider's logo on a neutral tile; a letter for providers without one.
fn avatar(id: &str, name: &str, cx: &App) -> AnyElement {
    let colors = &cx.theme().colors;
    let tile = div()
        .size(px(32.))
        .flex_none()
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .bg(colors.element_background)
        .border_1()
        .border_color(colors.border_variant);
    match provider_logo(id) {
        Some(logo) => tile
            .child(gpui::svg().path(logo.path()).size(px(18.)).text_color(colors.text))
            .into_any_element(),
        None => tile
            .text_color(colors.text)
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.chars().next().unwrap_or('?').to_uppercase().to_string())
            .into_any_element(),
    }
}

/// A provider id as people know it: "claude-bridge" is Claude Code,
/// "openai-codex" ChatGPT. Unknown ids are title-cased ("my-proxy" → "My proxy").
pub fn provider_label(id: &str) -> String {
    let known = match id {
        "claude-bridge" => "Claude Code",
        "anthropic" => "Anthropic",
        "openai" => "OpenAI",
        "openai-codex" => "ChatGPT",
        "github-copilot" => "GitHub Copilot",
        "openrouter" => "OpenRouter",
        "google" | "google-gemini" => "Google",
        "google-gemini-cli" => "Gemini CLI",
        "google-antigravity" => "Antigravity",
        "xai" => "xAI",
        "groq" => "Groq",
        "mistral" => "Mistral",
        "deepseek" => "DeepSeek",
        "cerebras" => "Cerebras",
        "amazon-bedrock" => "Amazon Bedrock",
        "azure-openai-responses" => "Azure OpenAI",
        "vercel-ai-gateway" => "Vercel AI Gateway",
        "zai" => "Z.ai",
        "minimax" => "MiniMax",
        "kimi-coding" => "Kimi",
        "moonshotai" => "Moonshot",
        "huggingface" => "Hugging Face",
        "ollama" => "Ollama",
        "lmstudio" => "LM Studio",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let words = id.replace(['-', '_'], " ");
    let mut chars = words.chars();
    chars.next().map(|first| first.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// A model as the picker shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct PickerModel {
    pub provider: String,
    pub id: String,
    /// The name without the context size, which shows in its own column.
    pub name: String,
    pub reasoning: bool,
    /// Context window in tokens, when pi knows it.
    pub context: Option<u64>,
}

/// pi's model list made fit for a picker: context sizes moved out of names
/// ("Claude Opus 5 1M" -> "Claude Opus 5" + 1M), "(latest)" aliases dropped
/// (they point at older models), and one entry per provider and name.
pub fn picker_models(models: &[Value]) -> Vec<PickerModel> {
    let mut seen = std::collections::HashSet::new();
    models
        .iter()
        .filter_map(|model| {
            let text = |key: &str| model[key].as_str().unwrap_or_default().to_string();
            let raw = Some(text("name")).filter(|name| !name.is_empty()).unwrap_or_else(|| text("id"));
            if raw.to_lowercase().contains("(latest)") || text("id").ends_with("-latest") {
                return None;
            }
            let name = strip_context(&raw);
            let provider = text("provider");
            seen.insert((provider.clone(), name.to_lowercase())).then(|| PickerModel {
                provider,
                id: text("id"),
                name,
                reasoning: model["reasoning"].as_bool().unwrap_or(false),
                context: model["contextWindow"].as_u64(),
            })
        })
        .collect()
}

/// "Claude Opus 5 1M" -> "Claude Opus 5"; "GPT-6 (200K)" -> "GPT-6".
pub fn strip_context(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let is_size = |word: &str| {
        let word = word.trim_matches(|c| c == '(' || c == ')');
        let upper = word.to_uppercase();
        (upper.ends_with('K') || upper.ends_with('M'))
            && upper.len() > 1
            && upper[..upper.len() - 1].chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() && is_size(last) => rest.join(" "),
        _ => name.to_string(),
    }
}

/// 1_000_000 -> "1M", 200_000 -> "200K".
pub fn format_context(tokens: u64) -> String {
    if tokens >= 1_000_000 && tokens.is_multiple_of(1_000_000) {
        format!("{}M", tokens / 1_000_000)
    } else if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.)
    } else {
        format!("{}K", tokens / 1000)
    }
}

/// pi provider ids (and regional variants like `minimax-cn`) to their logos.
pub fn provider_logo(id: &str) -> Option<IconName> {
    let logos: [(&str, IconName); 32] = [
        ("claude-code", IconName::LogoClaudecode),
        ("anthropic", IconName::LogoClaude),
        ("openai", IconName::LogoOpenai),
        ("github-copilot", IconName::LogoGithubcopilot),
        ("openrouter", IconName::LogoOpenrouter),
        ("kimi", IconName::LogoKimi),
        ("meta", IconName::LogoMeta),
        ("xai", IconName::LogoXai),
        ("amazon-bedrock", IconName::LogoBedrock),
        ("ant-ling", IconName::LogoAntgroup),
        ("azure", IconName::LogoAzure),
        ("baseten", IconName::LogoBaseten),
        ("cerebras", IconName::LogoCerebras),
        ("cloudflare", IconName::LogoCloudflare),
        ("deepseek", IconName::LogoDeepseek),
        ("fireworks", IconName::LogoFireworks),
        ("google-vertex", IconName::LogoVertexai),
        ("google", IconName::LogoGemini),
        ("groq", IconName::LogoGroq),
        ("huggingface", IconName::LogoHuggingface),
        ("minimax", IconName::LogoMinimax),
        ("mistral", IconName::LogoMistral),
        ("moonshot", IconName::LogoMoonshot),
        ("nvidia", IconName::LogoNvidia),
        ("opencode", IconName::LogoOpencode),
        ("qwen", IconName::LogoQwen),
        ("together", IconName::LogoTogether),
        ("typesafe", IconName::LogoTypesafeai),
        ("vercel", IconName::LogoVercel),
        ("xiaomi", IconName::LogoXiaomimimo),
        ("zai", IconName::LogoZai),
        ("ollama", IconName::LogoOllama),
    ];
    logos
        .into_iter()
        .find(|(prefix, _)| id == *prefix || id.starts_with(&format!("{prefix}-")))
        .map(|(_, logo)| logo)
}

/// An indeterminate bar: pi install reports no percentage, so a segment
/// sweeps across instead of a number that would be made up.
fn progress_bar(cx: &App) -> AnyElement {
    let colors = &cx.theme().colors;
    const SEGMENT: f32 = 0.35;
    let sweep = crate::ui::animation_phase(Duration::from_millis(1400));
    div()
        .relative()
        .mt(px(6.))
        .h(px(4.))
        .w_full()
        .max_w(px(260.))
        .rounded_full()
        .overflow_hidden()
        .bg(colors.element_background)
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .left(relative(sweep * (1. + SEGMENT) - SEGMENT))
                .w(relative(SEGMENT))
                .rounded_full()
                .bg(colors.text_accent),
        )
        .into_any_element()
}

/// The one action that matters in a row: a small pill in the text color.
fn connect_button(id: &str, label: &'static str, cx: &App) -> gpui::Stateful<gpui::Div> {
    let colors = &cx.theme().colors;
    let raised = colors.elevated_surface_background;
    h_flex()
        .id(SharedString::from(id.to_string()))
        .h(px(32.))
        .min_w(px(88.))
        .px(px(12.))
        .justify_center()
        .rounded(px(4.))
        .bg(raised)
        .border_1()
        .border_color(colors.border)
        .text_color(colors.text)
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(raised.blend(colors.text.opacity(0.08))))
        .active(|style| style.bg(raised.blend(colors.text.opacity(0.12))))
        .child(label)
}

fn connected(cx: &App) -> AnyElement {
    let _ = cx;
    h_flex()
        .gap(px(6.))
        .child(Indicator::dot(Color::Success))
        .child(Label::new("Connected").size(LabelSize::Small).color(Color::Muted))
        .into_any_element()
}

/// Friendlier names for the sign-ins people look for.
fn account_names(provider: &Provider) -> (String, String) {
    match provider.id.as_str() {
        "openai-codex" => ("ChatGPT".into(), "Your Plus or Pro plan, through Codex".into()),
        "github-copilot" => ("GitHub Copilot".into(), "Your Copilot plan".into()),
        "openrouter" => ("OpenRouter".into(), "One account, hundreds of models".into()),
        _ => {
            let (name, _) = provider.oauth.clone().unwrap_or_default();
            let (heading, plan) = split_plan(&name);
            (heading, plan.unwrap_or_else(|| format!("{} models", provider.models)))
        }
    }
}

fn pill(text: &str, cx: &App) -> AnyElement {
    let colors = &cx.theme().colors;
    div()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .border_1()
        .border_color(colors.border_variant)
        .child(
            Label::new(text.to_string())
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .into_any_element()
}

/// Level color: calm until 70 %, then warning, then error.
fn level(percent: f32, cx: &App) -> Hsla {
    let colors = &cx.theme().colors;
    if percent >= 90. {
        colors.error
    } else if percent >= 70. {
        colors.warning
    } else {
        colors.text_accent
    }
}

/// How far through its window a limit is, 0..1, when that is known.
fn elapsed_fraction(window: &UsageWindow, now_ms: u64) -> Option<f32> {
    let length = window.window_minutes? as f64 * 60_000.;
    let left = window.resets_at?.saturating_sub(now_ms) as f64;
    (length > 0.).then(|| (1. - left / length).clamp(0., 1.) as f32)
}

fn meter(window: &UsageWindow, now_ms: u64, cx: &App) -> AnyElement {
    let colors = &cx.theme().colors;
    let percent = window.used_percent.clamp(0., 100.);
    let color = level(percent, cx);
    let pace = elapsed_fraction(window, now_ms);
    let mut caption = Vec::new();
    if let Some(resets_at) = window.resets_at {
        let left = Duration::from_millis(resets_at.saturating_sub(now_ms));
        caption.push(format!("Resets in {}", format_left(left)));
    }
    if let Some(pace) = pace {
        let delta = percent - pace * 100.;
        caption.push(if delta.abs() < 5. {
            "on pace".to_string()
        } else if delta > 0. {
            format!("{:.0}% ahead of pace", delta)
        } else {
            format!("{:.0}% in reserve", -delta)
        });
    }
    v_flex()
        .gap(px(6.))
        .child(
            h_flex()
                .items_baseline()
                .child(Label::new(window.label.clone()).size(LabelSize::Small).color(Color::Muted))
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text)
                        .child(format!("{percent:.0}%")),
                ),
        )
        .child(
            div()
                .relative()
                .h(px(8.))
                .w_full()
                .rounded_full()
                .bg(colors.element_background)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(relative(percent / 100.))
                        .rounded_full()
                        .bg(color),
                )
                // Where even use would be by now.
                .children(pace.map(|pace| {
                    div()
                        .absolute()
                        .top(px(-3.))
                        .left(relative(pace))
                        .w(px(2.))
                        .h(px(14.))
                        .rounded_full()
                        .bg(colors.text_muted)
                })),
        )
        .when(!caption.is_empty(), |this| {
            this.child(
                Label::new(caption.join(" · "))
                    .size(LabelSize::XSmall)
                    .color(Color::Placeholder),
            )
        })
        .into_any_element()
}

/// "OpenAI (ChatGPT Plus/Pro)" → ("OpenAI", Some("ChatGPT Plus/Pro")).
fn split_plan(name: &str) -> (String, Option<String>) {
    match name.strip_suffix(')').and_then(|rest| rest.split_once(" (")) {
        Some((heading, plan)) => (heading.to_string(), Some(plan.to_string())),
        None => (name.to_string(), None),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}

/// "3d 4h", "2h 14m", "9m".
fn format_left(left: Duration) -> String {
    let minutes = left.as_secs().div_ceil(60);
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

fn short_name(provider: &str) -> SharedString {
    match provider {
        "openai-codex" => "ChatGPT",
        "github-copilot" => "Copilot",
        "openrouter" => "OpenRouter",
        "anthropic" => "Claude",
        other => other,
    }
    .to_string()
    .into()
}

fn dashboard_url(provider: &str) -> Option<&'static str> {
    match provider {
        "openai-codex" => Some("https://chatgpt.com/codex/settings/usage"),
        "github-copilot" => Some("https://github.com/settings/copilot"),
        "openrouter" => Some("https://openrouter.ai/activity"),
        _ => None,
    }
}

fn parse_provider(value: &Value) -> Provider {
    let text = |key: &str| value[key].as_str().map(str::to_string);
    Provider {
        id: text("id").unwrap_or_default(),
        name: text("name").unwrap_or_default(),
        api_key: value["apiKey"].as_bool().unwrap_or(false),
        oauth: value["oauth"].as_object().map(|oauth| {
            (
                oauth["name"].as_str().unwrap_or_default().to_string(),
                oauth["subscription"].as_bool().unwrap_or(false),
            )
        }),
        configured: value["configured"].as_bool().unwrap_or(false),
        source: text("source"),
        stored: text("stored"),
        models: value["models"].as_u64().unwrap_or_default(),
    }
}

fn parse_usage(provider: &str, value: &Value) -> ProviderUsage {
    ProviderUsage {
        provider: provider.to_string(),
        plan: value["plan"].as_str().map(str::to_string),
        windows: value["windows"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|window| UsageWindow {
                label: window["label"].as_str().unwrap_or_default().to_string().into(),
                window_minutes: window["windowMinutes"].as_u64(),
                used_percent: window["usedPercent"].as_f64().unwrap_or_default() as f32,
                resets_at: window["resetsAt"].as_f64().map(|ms| ms as u64),
            })
            .collect(),
        credits: value["credits"]
            .as_object()
            .map(|credits| (credits["used"].as_f64().unwrap_or_default(), credits["limit"].as_f64())),
        error: value["error"].as_str().map(str::to_string),
    }
}

/// The installed pi package (where `dist/index.js` lives), found from the
/// `pi` executable: npm's `pi.cmd` shim on Windows, a symlink to
/// `dist/cli.js` elsewhere.
fn pi_package_root(executable: &Path) -> Option<PathBuf> {
    const PACKAGE: &str = "node_modules/@earendil-works/pi-coding-agent";
    let resolved = executable.canonicalize().unwrap_or_else(|_| executable.to_path_buf());
    resolved.ancestors().skip(1).find_map(|directory| {
        let nested = directory.join(PACKAGE);
        if nested.join("dist/index.js").is_file() {
            return Some(nested);
        }
        let manifest = std::fs::read_to_string(directory.join("package.json")).ok()?;
        (manifest.contains("\"@earendil-works/pi-coding-agent\"")
            && directory.join("dist/index.js").is_file())
        .then(|| directory.to_path_buf())
    })
}

/// Writes the embedded bridge next to the app's data and starts it with node.
fn spawn_bridge(
    executable: &Path,
) -> Result<(JsonlProcess, futures::channel::mpsc::Receiver<JsonlMessage>), String> {
    const SOURCE: &str = include_str!("../extensions/pi-auth-bridge.mjs");
    let root = pi_package_root(executable)
        .ok_or("Could not find pi's package next to the pi command, so its login cannot be used here.")?;
    let dir = crate::sessions::app_data_directory()
        .ok_or("No app data folder.")?
        .join("extensions");
    let path = dir.join("pi-auth-bridge.mjs");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(SOURCE) {
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, SOURCE))
            .map_err(|error| format!("Could not write the provider bridge: {error}"))?;
    }
    let node = pi::find_executable("node").ok_or("Node.js was not found. pi needs it too.")?;
    let mut command = crate::platform::command(&node);
    command
        .arg(&path)
        .arg(&root)
        .env("PATH", pi::path_with_executable_dir(&node));
    JsonlProcess::spawn(&mut command).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pace_is_the_elapsed_share_of_the_window() {
        let window = UsageWindow {
            label: "5-hour".into(),
            window_minutes: Some(300),
            used_percent: 40.,
            resets_at: Some(1_000_000 + 150 * 60_000),
        };
        let pace = elapsed_fraction(&window, 1_000_000).unwrap();
        assert!((pace - 0.5).abs() < 1e-6);
        let unknown = UsageWindow { window_minutes: None, ..window };
        assert!(elapsed_fraction(&unknown, 1_000_000).is_none());
    }

    #[test]
    fn usage_parses_bridge_output() {
        let usage = parse_usage(
            "openrouter",
            &json!({ "windows": [{ "label": "Key limit", "usedPercent": 25.0 }], "credits": { "used": 2.5, "limit": 10.0 } }),
        );
        assert_eq!(usage.windows.len(), 1);
        assert_eq!(usage.credits, Some((2.5, Some(10.))));
    }

    #[test]
    fn plan_names_split_off_the_brackets() {
        assert_eq!(split_plan("OpenAI (ChatGPT Plus/Pro)"), ("OpenAI".into(), Some("ChatGPT Plus/Pro".into())));
        assert_eq!(split_plan("Radius"), ("Radius".into(), None));
    }

    #[test]
    fn terminal_colors_are_stripped() {
        assert_eq!(strip_ansi("\u{1b}[1mOpen\u{1b}[0m https://claude.ai/x"), "Open https://claude.ai/x");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn picker_models_split_context_and_drop_aliases() {
        let models = picker_models(&[
            json!({ "provider": "a", "id": "opus-5", "name": "Claude Opus 5 1M", "contextWindow": 1_000_000, "reasoning": true }),
            json!({ "provider": "a", "id": "opus-5-200k", "name": "Claude Opus 5", "contextWindow": 200_000 }),
            json!({ "provider": "a", "id": "opus-4-5", "name": "Claude Opus 4.5 (latest)" }),
            json!({ "provider": "a", "id": "gpt", "name": "GPT-6 (200K)" }),
        ]);
        let names: Vec<&str> = models.iter().map(|model| model.name.as_str()).collect();
        assert_eq!(names, ["Claude Opus 5", "GPT-6"]);
        assert_eq!(models[0].context, Some(1_000_000));
        assert_eq!(format_context(1_000_000), "1M");
        assert_eq!(format_context(200_000), "200K");
    }

    #[test]
    fn time_left_reads_naturally() {
        assert_eq!(format_left(Duration::from_secs(9 * 60)), "9m");
        assert_eq!(format_left(Duration::from_secs(2 * 3600 + 14 * 60)), "2h 14m");
        assert_eq!(format_left(Duration::from_secs(3 * 86400 + 4 * 3600)), "3d 4h");
    }
}
