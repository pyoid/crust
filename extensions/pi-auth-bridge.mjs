// Windowpane auth bridge. Drives pi's own ModelRuntime (same auth.json, same
// OAuth flows as `/login`) and reads plan usage, over JSON lines on stdio.
//
// Usage: node pi-auth-bridge.mjs <pi package root>
// In:  {"id":1,"method":"list"}
//      {"id":2,"method":"login","provider":"openai-codex","type":"oauth"}
//      {"method":"answer","promptId":"2:0","value":"..."}   (a prompt's answer)
//      {"method":"cancel","login":2}
//      {"id":3,"method":"logout","provider":"openai-codex"}
//      {"id":4,"method":"setKey","provider":"openrouter","key":"..."}
//      {"id":5,"method":"usage"}
// Out: {"id":1,"result":...} or {"id":1,"error":"..."}
//      {"event":"auth","login":2,"type":"auth_url"|"device_code"|"info"|"progress",...}
//      {"event":"prompt","login":2,"promptId":"2:0","type":"text"|"secret"|"select"|"manual_code",...}

import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";
import { join } from "node:path";

const send = (message) => process.stdout.write(`${JSON.stringify(message)}\n`);

const root = process.argv[2];
let ModelRuntime, getAgentDir;
try {
	({ ModelRuntime, getAgentDir } = await import(pathToFileURL(join(root, "dist", "index.js")).href));
} catch (error) {
	send({ event: "fatal", error: `cannot load pi from ${root}: ${error.message}` });
	process.exit(1);
}
const runtime = await ModelRuntime.create();

const OAUTH_HIDDEN = new Set(["anthropic"]);

const prompts = new Map(); // promptId -> { resolve, reject }
const logins = new Map(); // login id -> AbortController

async function list() {
	const stored = await runtime.listCredentials();
	return runtime.getProviders().map((provider) => {
		// Anthropic's terms bar third-party apps from offering Claude.ai subscription login
		// (https://code.claude.com/docs/en/legal-and-compliance), so the GUI never offers it.
		const oauth = OAUTH_HIDDEN.has(provider.id) ? undefined : provider.auth?.oauth;
		const status = runtime.getProviderAuthStatus(provider.id) ?? {};
		return {
			id: provider.id,
			name: provider.name,
			apiKey: Boolean(provider.auth?.apiKey?.login),
			oauth: oauth ? { name: oauth.name, subscription: Boolean(oauth.isSubscription) } : null,
			configured: runtime.hasConfiguredAuth(provider.id),
			source: status.source ?? null,
			stored: stored.find((credential) => credential.providerId === provider.id)?.type ?? null,
			models: provider.getModels().length,
		};
	});
}

async function login(id, providerId, type) {
	if (type === "oauth" && OAUTH_HIDDEN.has(providerId)) throw new Error("This app does not offer subscription login for this provider. Use an API key.");
	const abort = new AbortController();
	logins.set(id, abort);
	let counter = 0;
	const interaction = {
		signal: abort.signal,
		notify: (event) => send({ ...event, event: "auth", login: id }),
		prompt: ({ signal: _signal, ...prompt }) =>
			new Promise((resolve, reject) => {
				const promptId = `${id}:${counter++}`;
				prompts.set(promptId, { resolve, reject });
				abort.signal.addEventListener(
					"abort",
					() => {
						prompts.delete(promptId);
						reject(new Error("cancelled"));
					},
					{ once: true },
				);
				send({ ...prompt, event: "prompt", login: id, promptId });
			}),
	};
	try {
		await runtime.login(providerId, type, interaction);
		return "ok";
	} finally {
		logins.delete(id);
	}
}

// ---- Usage ---------------------------------------------------------------
// Each reader returns { plan?, windows: [{ label, windowMinutes?, usedPercent, resetsAt? }], credits? }
// or null when the provider has nothing to report. All reads are GETs that
// send no prompt, so polling never spends quota.

async function bearer(providerId) {
	const resolved = await runtime.getAuth(providerId).catch(() => undefined);
	const auth = resolved?.auth;
	if (!auth) return undefined;
	const header = Object.entries(auth.headers ?? {}).find(([name]) => name.toLowerCase() === "authorization")?.[1];
	if (typeof header === "string") return header.replace(/^Bearer\s+/i, "");
	return auth.apiKey;
}

async function getJson(url, headers) {
	const response = await fetch(url, { headers, signal: AbortSignal.timeout(10_000) });
	if (!response.ok) throw new Error(`${new URL(url).host} answered ${response.status}`);
	return response.json();
}

const isoToMs = (value) => (value ? Date.parse(value) || undefined : undefined);

const readers = {
	// ChatGPT Plus/Pro (Codex). The endpoint the Codex CLI's /status reads; not a documented public API.
	async "openai-codex"() {
		if (!runtime.isUsingOAuth("openai-codex")) return null;
		const resolved = await runtime.getAuth("openai-codex").catch(() => undefined);
		const token = await bearer("openai-codex");
		if (!token) return null;
		const headers = { authorization: `Bearer ${token}` };
		const account = Object.entries(resolved?.auth?.headers ?? {}).find(([name]) => name.toLowerCase() === "chatgpt-account-id")?.[1];
		if (account) headers["chatgpt-account-id"] = account;
		const data = await getJson("https://chatgpt.com/backend-api/wham/usage", headers);
		const windows = [];
		for (const [key, fallback] of [["primary_window", "Session"], ["secondary_window", "Weekly"]]) {
			const entry = data?.rate_limit?.[key];
			if (!entry || typeof entry.used_percent !== "number") continue;
			const windowMinutes = entry.limit_window_seconds ? Math.round(entry.limit_window_seconds / 60) : undefined;
			const resetsAt = entry.reset_at ? entry.reset_at * 1000 : entry.reset_after_seconds ? Date.now() + entry.reset_after_seconds * 1000 : undefined;
			windows.push({ label: fallback, windowMinutes, usedPercent: entry.used_percent, resetsAt });
		}
		return windows.length ? { plan: data?.plan_type, windows } : null;
	},

	// GitHub Copilot. The endpoint VS Code's Copilot status reads; not a documented public API.
	async "github-copilot"() {
		if (!runtime.hasConfiguredAuth("github-copilot")) return null;
		const stored = await runtime.listCredentials();
		if (!stored.some((credential) => credential.providerId === "github-copilot")) return null;
		const token = await bearer("github-copilot");
		if (!token) return null;
		const data = await getJson("https://api.github.com/copilot_internal/user", {
			authorization: `token ${token}`,
			accept: "application/json",
		}).catch(() => null);
		const snapshots = data?.quota_snapshots;
		if (!snapshots) return null;
		const windows = [];
		const resetsAt = isoToMs(data.quota_reset_date_utc ?? data.quota_reset_date);
		for (const [key, label] of [["premium_interactions", "Premium requests"], ["chat", "Chat"], ["completions", "Completions"]]) {
			const entry = snapshots[key];
			if (!entry || entry.unlimited || typeof entry.percent_remaining !== "number") continue;
			windows.push({ label, usedPercent: 100 - entry.percent_remaining, resetsAt });
		}
		return windows.length ? { plan: data.copilot_plan, windows } : null;
	},

	// OpenRouter. Documented: https://openrouter.ai/docs/api-reference/limits
	async openrouter() {
		if (!runtime.hasConfiguredAuth("openrouter")) return null;
		const token = await bearer("openrouter");
		if (!token) return null;
		const { data } = await getJson("https://openrouter.ai/api/v1/key", { authorization: `Bearer ${token}` });
		if (!data) return null;
		const windows = [];
		if (typeof data.limit === "number" && data.limit > 0) {
			windows.push({ label: data.limit_reset ? `Key limit (${data.limit_reset})` : "Key limit", usedPercent: (100 * (data.usage ?? 0)) / data.limit });
		}
		return { windows, credits: { used: data.usage ?? 0, limit: data.limit ?? null, remaining: data.limit_remaining ?? null, freeTier: Boolean(data.is_free_tier) } };
	},
};

async function usage() {
	const results = {};
	await Promise.all(
		Object.entries(readers).map(async ([providerId, read]) => {
			try {
				const value = await read();
				if (value) results[providerId] = value;
			} catch (error) {
				results[providerId] = { error: error.message, windows: [] };
			}
		}),
	);
	return results;
}

// ---- OpenAI-compatible endpoints -------------------------------------------
// Adds a provider to pi's models.json, with the models the endpoint lists at
// GET <baseUrl>/models. Works for Ollama, LM Studio, llama.cpp, vLLM, gateways.

async function addEndpoint({ provider, name, baseUrl, key }) {
	if (!/^[a-z0-9][a-z0-9-]*$/.test(provider ?? "")) throw new Error("The ID can only use a-z, 0-9 and dashes.");
	let url;
	try {
		url = new URL(baseUrl);
	} catch {
		throw new Error("The base URL is not a valid URL.");
	}
	const base = url.href.replace(/\/+$/, "");
	const headers = key ? { authorization: `Bearer ${key}` } : {};
	const listed = await getJson(`${base}/models`, headers).catch((error) => {
		throw new Error(`Could not list models at ${base}/models (${error.message}).`);
	});
	const ids = (listed?.data ?? listed?.models ?? []).map((model) => model.id ?? model.name).filter(Boolean);
	if (!ids.length) throw new Error(`${base}/models listed no models.`);

	const { readFile, writeFile, mkdir } = await import("node:fs/promises");
	const path = join(getAgentDir(), "models.json");
	let config = {};
	try {
		config = JSON.parse(await readFile(path, "utf8"));
	} catch (error) {
		// Never overwrite a file we could not read as JSON (it may hold comments or hand edits).
		if (error.code !== "ENOENT") throw new Error(`${path} is not plain JSON; add the endpoint there by hand.`);
	}
	config.providers ??= {};
	config.providers[provider] = {
		...(config.providers[provider] ?? {}),
		...(name ? { name } : {}),
		baseUrl: base,
		api: "openai-completions",
		...(key ? { apiKey: key } : {}),
		models: ids.map((id) => ({ id })),
	};
	await mkdir(getAgentDir(), { recursive: true });
	await writeFile(path, `${JSON.stringify(config, null, 2)}\n`);
	await runtime.refresh().catch(() => {});
	return { models: ids.length, path };
}

// ---- Claude Code -----------------------------------------------------------
// Claude Pro/Max goes through Anthropic's own Claude Code (pi-claude-bridge
// runs it via the official Agent SDK). The app never handles those
// credentials: it only checks that Claude Code has a login file.

async function findClaude() {
	const { existsSync, readdirSync } = await import("node:fs");
	const names = process.platform === "win32" ? ["claude.exe", "claude.cmd"] : ["claude"];
	for (const dir of (process.env.PATH ?? "").split(process.platform === "win32" ? ";" : ":")) {
		for (const name of names) {
			if (dir && existsSync(join(dir, name))) return join(dir, name);
		}
	}
	// The Agent SDK that pi-claude-bridge installs ships Claude Code's binary.
	const stack = [[getAgentDir(), 0]];
	while (stack.length) {
		const [dir, depth] = stack.pop();
		let entries = [];
		try {
			entries = readdirSync(dir, { withFileTypes: true });
		} catch {
			continue;
		}
		for (const entry of entries) {
			const path = join(dir, entry.name);
			if (entry.isFile() && names.includes(entry.name) && path.includes("claude-agent-sdk")) return path;
			if (entry.isDirectory() && depth < 9 && entry.name !== "sessions") stack.push([path, depth + 1]);
		}
	}
	return null;
}

async function claudeCode() {
	const { readFile } = await import("node:fs/promises");
	const { existsSync } = await import("node:fs");
	const { homedir } = await import("node:os");
	let installed = false;
	try {
		const settings = JSON.parse(await readFile(join(getAgentDir(), "settings.json"), "utf8"));
		installed = JSON.stringify(settings.packages ?? []).includes("pi-claude-bridge");
	} catch {}
	const cli = await findClaude();
	// Claude Code answers for itself; the file check is only for when it is missing.
	if (cli) {
		const { execFile } = await import("node:child_process");
		const status = await new Promise((resolve) =>
			execFile(cli, ["auth", "status", "--json"], { timeout: 15000, windowsHide: true }, (_error, stdout) => {
				try {
					resolve(JSON.parse(stdout));
				} catch {
					resolve(null);
				}
			}),
		);
		if (status) return { installed, cli, signedIn: Boolean(status.loggedIn), email: status.email ?? null };
	}
	const configDir = process.env.CLAUDE_CONFIG_DIR || join(homedir(), ".claude");
	// macOS keeps the login in the Keychain, which we do not touch: unknown there.
	const signedIn = process.platform === "darwin" ? null : existsSync(join(configDir, ".credentials.json"));
	return { installed, cli, signedIn, email: null };
}

// ---- Loop ------------------------------------------------------------------

const handlers = {
	list,
	usage,
	claudeCode,
	models: async () =>
		(await runtime.getAvailable()).map((model) => ({ provider: model.provider, id: model.id, name: model.name ?? model.id })),
	addEndpoint,
	login: ({ id, provider, type }) => login(id, provider, type),
	logout: async ({ provider }) => {
		await runtime.logout(provider);
		return "ok";
	},
	setKey: async ({ provider, key }) => {
		// The api-key login asks for the key through a secret prompt; answer it ourselves.
		await runtime.login(provider, "api_key", {
			notify() {},
			prompt: async (prompt) => {
				if (prompt.type === "secret" || prompt.type === "text") return key;
				throw new Error(`unexpected prompt: ${prompt.message}`);
			},
		});
		return "ok";
	},
};

createInterface({ input: process.stdin }).on("line", async (line) => {
	let message;
	try {
		message = JSON.parse(line);
	} catch {
		return;
	}
	if (message.method === "answer") {
		const pending = prompts.get(message.promptId);
		prompts.delete(message.promptId);
		pending?.resolve(String(message.value ?? ""));
		return;
	}
	if (message.method === "cancel") {
		logins.get(message.login)?.abort();
		return;
	}
	const handler = handlers[message.method];
	if (!handler) return send({ id: message.id, error: `unknown method ${message.method}` });
	try {
		send({ id: message.id, result: await handler(message) });
	} catch (error) {
		send({ id: message.id, error: error?.message ?? String(error) });
	}
});
