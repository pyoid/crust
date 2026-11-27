/**
 * Windowpane bridge.
 *
 * Pi GPUI loads this file with `pi --mode rpc --extension <path>` for its
 * own pi processes only; nothing is installed. It fills two gaps in pi's RPC
 * protocol:
 *
 * 1. Moving within the session tree: the app sends
 *    `/pi-gpui-navigate <entryId> [summarize]` as a prompt and reloads the
 *    transcript when pi answers "handled".
 * 2. Usage details for the context popover: the last turn's tokens, the
 *    prompt cache lifetime, whether the provider bills a subscription, and
 *    plan limits from provider response headers. They are published as JSON
 *    through `setStatus("pi-gpui:usage", ...)`, which RPC forwards.
 */
const STATUS_KEY = "pi-gpui:usage";
const TITLE_KEY = "pi-gpui:title";

/** First line, no quotes or "Title:" label, at most 60 characters. */
export function cleanTitle(text: string): string {
	let title = (text.split(/\r?\n/).find((line) => line.trim()) ?? "").trim();
	title = title.replace(/^title\s*[:\-]\s*/i, "").replace(/^["'`*]+|["'`*.!]+$/g, "").trim();
	return title.length > 60 ? `${title.slice(0, 59).trimEnd()}…` : title;
}

type PlanLimit = { windowMinutes: number; usedPercent: number; resetsAt?: number };

export default function (pi: any) {
	let limits: { provider: string; limits: PlanLimit[] } | undefined;

	// Windowpane themes: the app watches this folder and lists new files in
	// Settings → Theme at once, no restart.
	const themesDir: string | undefined = process.env.WINDOWPANE_THEMES_DIR;
	if (themesDir) {
		const color = { type: "string", description: "Hex color, like #0f1115" };
		pi.registerTool({
			name: "windowpane_theme",
			label: "Windowpane theme",
			description:
				"Create or update a color theme for the Windowpane app the user is chatting in. Six seed colors are enough; everything else is derived. The theme shows up in Settings → Theme immediately. Use it when the user asks for a new look, theme or color scheme.",
			parameters: {
				type: "object",
				properties: {
					name: { type: "string", description: "Theme name shown in Settings, e.g. Midnight" },
					background: color,
					text: color,
					accent: color,
					added: { ...color, description: "Color for added lines and success" },
					removed: { ...color, description: "Color for removed lines and errors" },
					warning: color,
				},
				required: ["name", "background", "text", "accent"],
			},
			async execute(_id: string, params: any) {
				const { mkdir, writeFile } = await import("node:fs/promises");
				const { join } = await import("node:path");
				const hex = /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/;
				const theme: Record<string, string> = { name: String(params.name).trim() };
				for (const key of ["background", "text", "accent", "added", "removed", "warning"]) {
					if (params[key] === undefined) continue;
					if (!hex.test(params[key])) throw new Error(`${key} must be a hex color like #1a2b3c`);
					theme[key] = params[key];
				}
				const slug = theme.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "theme";
				await mkdir(themesDir, { recursive: true });
				const file = join(themesDir, `${slug}.json`);
				await writeFile(file, `${JSON.stringify(theme, null, 2)}\n`);
				return {
					content: [{ type: "text", text: `Saved theme "${theme.name}". It is listed in Settings → Theme now; the user can pick it there.` }],
					details: { file },
				};
			},
		});
	}

	pi.registerCommand("pi-gpui-navigate", {
		description: "Internal: used by Pi GPUI to move within the session tree",
		handler: async (args: string, ctx: any) => {
			const [targetId, mode] = args.trim().split(/\s+/);
			if (!targetId) return;
			await ctx.waitForIdle?.();
			await ctx.navigateTree(targetId, { summarize: mode === "summarize" });
		},
	});

	const publish = (ctx: any) => {
		try {
			const model = ctx.model;
			if (!model || !ctx.hasUI) return;
			const branch = ctx.sessionManager.getBranch();
			const last = latestAssistantUsage(branch);
			let touchedAt: number | undefined;
			if (last && last.provider === model.provider && last.model === model.id) {
				touchedAt = last.at;
				for (const entry of branch) {
					if (entry.type !== "usage" || entry.kind !== "cache_warm" || entry.provider !== model.provider) continue;
					const at = Date.parse(entry.timestamp);
					if (Number.isFinite(at) && at > touchedAt) touchedAt = at;
				}
			}
			const retention = process.env.PI_CACHE_RETENTION === "long" ? "long" : "short";
			let subscription = model.provider === "kimi-coding";
			try {
				subscription ||= Boolean(ctx.modelRegistry?.isUsingOAuth?.(model));
			} catch {}
			ctx.ui.setStatus(
				STATUS_KEY,
				JSON.stringify({
					subscription,
					lastTurn: last?.counts,
					cacheSeconds: model.promptCache?.[retention],
					cacheTouchedAt: touchedAt,
					limits: limits && limits.provider === model.provider ? limits.limits : undefined,
				}),
			);
		} catch {}
	};

	// Chat titles, like Claude's and Codex's: after the first prompt, the
	// session's own model names it in a few words. Never overwrites a name.
	let titling = false;
	pi.on("before_agent_start", (event: any, ctx: any) => {
		const prompt = typeof event.prompt === "string" ? event.prompt.trim() : "";
		if (titling || !prompt || pi.getSessionName() || !ctx.model || !ctx.hasUI) return;
		titling = true;
		const model = ctx.model;
		(async () => {
			try {
				const response = await ctx.modelRegistry.complete(
					model,
					{
						systemPrompt:
							"You name chat sessions. Reply with only a title of 2 to 6 words for the user's request, in sentence case, with no quotes, no trailing punctuation and no preamble.",
						messages: [
							{
								role: "user",
								content: [{ type: "text", text: prompt.slice(0, 2000) }],
								timestamp: Date.now(),
							},
						],
					},
					{ cacheRetention: "none" },
				);
				const text = (response?.content ?? [])
					.filter((part: any) => part.type === "text")
					.map((part: any) => part.text)
					.join(" ");
				const title = cleanTitle(text);
				if (!title || pi.getSessionName()) return;
				pi.setSessionName(title);
				ctx.ui.setStatus(TITLE_KEY, title);
			} catch {
				titling = false; // try again on the next prompt
			}
		})();
	});

	pi.on("session_start", (_event: unknown, ctx: any) => publish(ctx));
	pi.on("model_select", (_event: unknown, ctx: any) => publish(ctx));
	pi.on("agent_settled", (_event: unknown, ctx: any) => publish(ctx));
	pi.on("after_provider_response", (event: any, ctx: any) => {
		const provider = ctx.model?.provider;
		if (!provider || event.status < 200 || event.status >= 300) return;
		const parsed = parsePlanLimits(event.headers ?? {});
		if (parsed.length === 0) return;
		limits = { provider, limits: parsed };
		publish(ctx);
	});
}

function latestAssistantUsage(branch: any[]) {
	for (let index = branch.length - 1; index >= 0; index -= 1) {
		const entry = branch[index];
		if (entry?.type !== "message" || entry.message?.role !== "assistant") continue;
		const message = entry.message;
		if (message.stopReason === "aborted" || message.stopReason === "error") continue;
		const { input = 0, output = 0, cacheRead = 0, cacheWrite = 0 } = message.usage ?? {};
		if (input + output + cacheRead + cacheWrite === 0) continue;
		return {
			counts: { input, output, cacheRead, cacheWrite },
			provider: message.provider,
			model: message.model,
			at: message.timestamp,
		};
	}
	return undefined;
}

/** Subscription limits: ChatGPT (Codex) and Claude unified rate-limit headers. */
function parsePlanLimits(raw: Record<string, string>): PlanLimit[] {
	const headers = new Map(Object.entries(raw).map(([name, value]) => [name.toLowerCase(), value]));
	const number = (name: string) => {
		const value = headers.get(name);
		if (value === undefined || value.trim() === "") return undefined;
		const parsed = Number(value);
		return Number.isFinite(parsed) ? parsed : undefined;
	};
	const limits: PlanLimit[] = [];
	for (const slot of ["primary", "secondary"]) {
		const windowMinutes = number(`x-codex-${slot}-window-minutes`);
		const usedPercent = number(`x-codex-${slot}-used-percent`);
		if (!windowMinutes || usedPercent === undefined) continue;
		const resetAt = number(`x-codex-${slot}-reset-at`);
		const resetAfter = number(`x-codex-${slot}-reset-after-seconds`);
		const resetsAt = resetAt ? resetAt * 1000 : resetAfter ? Date.now() + resetAfter * 1000 : undefined;
		limits.push({ windowMinutes, usedPercent, resetsAt });
	}
	for (const [slot, windowMinutes] of [["5h", 300], ["7d", 10080]] as const) {
		const utilization = number(`anthropic-ratelimit-unified-${slot}-utilization`);
		if (utilization === undefined) continue;
		const reset = number(`anthropic-ratelimit-unified-${slot}-reset`);
		limits.push({ windowMinutes, usedPercent: utilization * 100, resetsAt: reset ? reset * 1000 : undefined });
	}
	return limits;
}
