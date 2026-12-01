# Crust brand and design

This is the source of truth for how Crust looks, sounds and behaves. Every
screen, control and line of copy should be checkable against it. When the
code and this file disagree, one of them is a bug.

---

## 1. Who Crust is

**Crust is the warm, quick desktop home for the pi coding agent.** pi is the
filling, Crust is what holds it together and makes it nice to hold.

We are building a tool people keep open all day. It has to be calm enough to
work in for eight hours, fast enough that it never feels like the thing in
the way, and friendly enough that people *like* opening it.

### The three words

| Word | What it means in practice | What it is not |
|---|---|---|
| **Warm** | Golden accents on calm charcoal, soft round shapes, friendly words | Beige, brown, cosy-cafe kitsch |
| **Crafted** | Every pixel lines up, spacing follows the scale, states are complete, nothing jitters | Ornament, gradients, glass, decoration for its own sake |
| **Quick** | Native, instant, keyboard-first, says things in as few words as possible | Busy, dense, terse to the point of rude |

### Rules are a floor, not a cage

The platform guidelines (Fluent, WCAG, the research this file draws on) keep
Crust usable and accessible. Following them to the letter everywhere is how
software ends up as interchangeable corporate grey. So: accessibility rules
(contrast, focus, keyboard, hit targets) are never bent. Taste rules
(spacing tokens, radii, how plain a heading must be) may bend when breaking
them makes Crust more itself: a brand panel in tin teal, a heading that asks
"What are we baking?", a pie where a generic icon would go. Bend on purpose,
and only where it adds warmth.

### The charm budget

Crust should have personality. Corporate slop is the failure we fear most:
grey, interchangeable, "Welcome to your workspace" software. But charm is
seasoning, not the meal.

- **One playful moment per screen, at most.** A heading, an empty state, a
  loading verb. Never two competing for attention.
- **Charm lives where nothing is at stake.** Empty states, idle headings,
  waiting. Never in errors, permissions, money, data loss or anything a
  person must read carefully.
- **The pie is our mascot, not our wallpaper.** The mark shows up on the
  welcome screen, home, empty states and the app icon. It never becomes a
  pattern, a background or a loading animation people have to stare at.
- **Baking is the metaphor, used lightly.** pi "kneads" and "proofs" while it
  thinks. We do not rename features after pastry. Settings is Settings.

---

## 2. Voice and copy

### How Crust talks

Like a capable friend who happens to be very good at this. Plain, direct,
warm, a little dry. Short sentences. Verbs first.

- **Sentence case everywhere**, including buttons, headings and menu items.
- **Say what happens, not what the system is.** "pi asks before it edits a
  file" beats "Edit confirmation policy enabled".
- **Second person, present tense.** "You can change this any time."
- **No filler.** Cut "simply", "just", "please note", "successfully",
  "Welcome to your workspace".
- **Numbers are numbers.** "3 of 5", "74%", "Resets Thu 2:00 AM".
- **Name things the way the person would.** "Chats", not "Sessions list".
  "Model", not "LLM endpoint".

### Where the charm goes

| Place | Plain version | Crust version |
|---|---|---|
| Home heading | What should we build? | **What are we baking?** |
| Thinking indicator | Thinking… | Kneading… Proofing… Rolling out… Crimping… Baking… Glazing… (rotates, one per run) |
| Empty sidebar | No chats yet | **Nothing in the oven yet.** Chats and folders you open show up here. |
| No search results | No results | **No crumbs here.** Try another word. |
| All tasks done | Completed | **All done.** Fresh out of the oven. |
| Welcome | Welcome to Crust | **Welcome to Crust.** pi, fresh out of the oven. |

### Where the charm never goes

Errors, permission prompts, update dialogs, sign-in, billing and usage, and
anything destructive. These are written straight:

- Errors say **what happened, why if known, and what to do next**:
  "pi stopped. It couldn't find Node.js. Install Node 22 or newer, then
  restart pi."
- Destructive confirmations name the thing and the consequence:
  "Delete “Fix login bug”? This removes the chat from disk. You can't undo
  this."

---

## 3. Colour

### Brand colours

| Name | Hex | Role |
|---|---|---|
| **Crust gold** | `#E8A54B` | The accent on dark. The pie's crust. Primary actions, focus, selection marks, progress |
| **Baked gold** | `#8A5512` | The accent on light (5.0:1 on white) |
| **Filling** | `#B5532A` | The pie's filling. Logo only, and the "danger-adjacent" warmth in illustrations. Not a UI colour |
| **Tin teal** | `#1F3A4D` | The icon tile only. Not a UI colour |

One accent per screen. Gold marks **the one thing to do next** (Send, Continue,
the selected choice) and nothing else. Links use the accent too, underlined.

### Neutrals: charcoal and gold

True neutral charcoal greys, no brown and no blue cast, so the gold is the
only warmth on screen and it means something. Surfaces step **lighter** as
they come forward (dark theme), instead of relying on borders.

| Token | Dark | Light | Use |
|---|---|---|---|
| `base` | `#111214` | `#F3F3F4` | Title bar, sidebar, onboarding's side panel (the Windows base layer) |
| `surface` | `#18191C` | `#FBFBFB` | The content layer: chat, settings, home |
| `raised` | `#222327` | `#FFFFFF` | Composer, cards, chips |
| `overlay` | `#28292E` | `#FFFFFF` | Menus, popovers, palette, dialogs (plus shadow) |
| `text` | `#ECECEE` | `#1A1B1E` | Body text |
| `text-muted` | `#A6A8AF` | `#5B5D63` | Secondary text, labels |
| `text-faint` | `#8E9097` | `#6C6E74` | Hints, timestamps, placeholders (still 4.5:1 on surface) |
| `hairline` | `#2C2D31` | `#E3E4E7` | The only line we draw: dividers inside panels |

All text tokens meet **4.5:1** against every surface they sit on. Non-text
boundaries that matter (inputs, focus) meet **3:1**. Built-in themes are
checked by a test (`built_in_themes_meet_text_contrast`).

### Status

| | Dark | Light |
|---|---|---|
| Success | `#7BCB8B` | `#2A7A3E` |
| Warning | `#E8C35A` | `#8A6200` |
| Danger | `#F0857A` | `#B42318` |

Warning and gold are close in hue, so warnings always come with an icon and
words, never colour alone.

---

## 4. Shape, space and type

### Spacing scale

`4 · 8 · 12 · 16 · 24 · 32 · 48`. Nothing else.

- **4** inside a control (icon to label in a chip).
- **8** between related controls in a row, between rows in a menu group.
- **12** between a label and its control; between list items with content.
- **16** padding inside panels and cards; the side gutter in panels.
- **24** between sections in a panel; page margins.
- **32** between major regions (heading to composer on home).
- **48** above a page's hero heading.

### Radii

| Radius | Use |
|---|---|
| 6 | Rows inside menus and lists, small chips, inline code |
| 8 | Buttons, inputs, tooltips, code blocks |
| 12 | Cards (plan, tasks, subagents, queue), user messages, menus, popovers, the palette, dialogs |
| 16 | The onboarding choice cards |
| 24 | The composer: the app's front door |
| full | Pills (model chip, permission chip, send button, search) |

### Borders: almost never

**Popovers, menus, the palette and dialogs have no outline.** They float on a
lighter `overlay` fill with a soft shadow. A border is used only where a
boundary carries meaning: text inputs (so you can see where to click), the
selected choice in a set of cards (in gold), and tables in rendered markdown.
Dividers inside a panel are a single `hairline` rule.

### Type

System UI font (Segoe UI Variable on Windows). Code in JetBrains Mono NL.
Two weights: **400** and **600**.

| Token | Size / line | Weight | Use |
|---|---|---|---|
| caption | 12 / 16 | 400 | Timestamps, key hints, meta |
| label | 13 / 18 | 400 or 600 | Chips, menu details, panel labels |
| body | 14 / 20 | 400 | UI text, chat text (chat uses the user's size, default 14 / 22) |
| subtitle | 16 / 22 | 600 | Panel and section titles |
| title | 20 / 28 | 600 | Dialog titles, onboarding step titles |
| display | 28 / 36 | 600 | Home and welcome headings, once per screen |

---

## 5. Layout

```
┌──────────────── title bar 48 ────────────────────────────────┐
│ ▢  Chat title            ( Search      Ctrl K )      ▢ ─ ▢ ✕ │
├──────────┬──────────────────────────────────────┬────────────┤
│ sidebar  │ content (max 760 wide, centred)      │ right panel│
│ 280      │                                      │ 320        │
│ base     │ surface, rounded top-left 8          │ surface    │
└──────────┴──────────────────────────────────────┴────────────┘
```

- **Two layers**: base (title bar, sidebar) and surface (content), the
  Windows shell model. The right panel sits on the content layer.
- **Title bar**: panel toggle, chat title or "Crust", centred search, update
  pill when there is one, right-panel toggle, window controls. Nothing else.
- **Sidebar**: New chat, Search, Providers; Pinned; Workspaces; a one-row
  footer with Settings, then Help and More as icons. "More" holds everything
  that used to live in the title bar's ⋯ menu.

---

## 6. Components

### Composer

```
╭──────────────────────────────────────────────────────────────╮
│  Message pi…                                                 │
│                                                              │
│  +  🎙                       ✦ Auto   Haiku 5.5 Medium ⌄   ◔  ↑ │
╰──────────────────────────────────────────────────────────────╯
```

- Left: **Attach** and **Dictate**. Right, in this order: **permission chip**,
  **model chip**, **context ring**, **send**. The context ring sits next to
  send because both answer "can I keep going?".
- All chips are 32 high, full radius, 12 horizontal padding, 8 apart.
- Text inset 20 from the left edge so the caret never meets the curve.
- Send is a 32 circle. Gold when there's something to send. While pi works
  and the box is empty it becomes stop: a `text`-coloured circle with a
  square.

### Popovers (model picker, context and usage, permissions, menus)

- `overlay` fill, radius 12, shadow, **no border**, padding 6.
- Rows: 32 high (40 with a description), radius 6, 10 horizontal padding.
- A popover opens toward the free space and never runs off the window.
- Section headings are sentence case at `label` size in `text-muted`,
  never ALL CAPS, never raw ids ("Claude Code", not "CLAUDE-BRIDGE").

### Model picker

Search on top. Models grouped by provider. The name on the left, the context
size in its own muted column on the right; never "1M" twice. No "(latest)"
aliases. Thinking level is a segmented row at the bottom: Off, Low, Medium,
High, Extra high.

### Context and usage popover

Opened from the context ring. 340 wide. Three sections:

1. **Context window**: a bar, "6k of 1M tokens · 1%", and when it compacts.
2. **Plan usage limits** (when the provider reports them): one row per
   window with a bar, the percentage and when it resets. Exactly the shape
   people know from Claude.
3. **This chat**: input, output, cache and cost, in a quiet two-column list.

### Right panel

A stack of sections, each with a title row (click to fold) and a body. People
choose which sections show and in what order (right-click a title, or the
panel's ⋯). The default stack:

| Section | Shows |
|---|---|
| **Workspace** | The folder, the branch, open in Explorer or the terminal |
| **Context** | The same bar as the composer ring, with a "Compact" action |
| **Usage** | Plan limits with bars and reset times |
| **Tasks** | The current task list (Everyday and Agentic pi) |
| **Changes** | Files changed in this chat with +n −n, click for the diff |
| **Files** | The workspace tree (folded by default) |

### Lists and rows

Sidebar and menu rows are 32 high, radius 6, a soft fill when selected and a
lighter one on hover. Times and counts sit right-aligned in `text-faint`; a
row's ⋯ replaces its time on hover and also opens on right-click.

### Buttons

| Kind | Look | Use |
|---|---|---|
| Primary | Gold fill, dark label | The one next step on a screen |
| Standard | `raised` fill, no border | Everything else that is a button |
| Subtle | Transparent, fill on hover | Icon buttons, toolbars |
| Danger | Red label on `raised`, red fill on hover | Only inside a confirmation |

---

## 7. Chat and markdown rhythm

Reading comfort matters more than density.

- One centred reading column, 760 wide, shared by the transcript and the
  composer.
- Paragraphs: 12 apart. Lists: 6 between items, muted bullets in an 18 slot.
- **Headings bind to what follows**: 600 weight, 1.43 / 1.21 / 1.07 of the
  body; 24 above and 8 below (h1, h2), 16 and 4 (h3 and smaller).
- Code blocks: radius 8, hairline border, a 32 header bar with the language
  and a copy button.
- Tables: hairline grid, 8 × 6 cell padding, header in 600.
- User messages: a fit-to-text bubble on the right, `raised` fill, hairline
  border, radius 12. Turns are 28 apart.
- **Work log**: tool calls and thinking are 28-high lines that stack with no
  gap: a 16 icon slot (red when failed), a muted verb ("Read", "Ran",
  "Edited") and the target in mono, then duration, status glyph and chevron.
  The whole line opens its details in a soft card indented to the label;
  edits show their diff, failures a faint red card. Thinking is one line,
  "Thought for 12 s", with the latest thought's title as a preview.
- Inline cards (plan, subagents, goal, tasks, queue): `raised` fill, hairline
  border, radius 12, a header with a 14 icon and a `label` title in
  `text-muted`.

---

## 8. Motion

Fluent's timings: **83 ms** for hover and press, **167 ms** for small
crossfades (a label changing), **250 ms** with ease-out for panels and pages
entering. Nothing bounces. Under reduced motion everything becomes an
instant change or a fade. Spinners and progress keep animating, because a
still indicator reads as frozen.

---

## 9. Onboarding

Four steps, each one screen, each skippable, with progress dots and Back.

1. **Make it yours**: the theme choice (Device, Light, Dark) as three
   previews, with "More themes" opening every theme.
2. **Pick your pi**: Classic, Everyday, Agentic as three cards, the selected
   one outlined in gold. Verbosity as a segmented control underneath.
3. **Connect**: the sign-in list. "Skip for now" until something connects.
4. **Gateways** (optional): Telegram, Discord, Slack.

Layout: a 320 side panel on the base layer (the pie, "Crust", "pi, fresh out
of the oven.", and the four steps with gold progress markers), and the step
on the content layer: a `display` heading with one muted line, the body, Back
bottom-left and the primary button bottom-right ("Start baking" on the last
step). Skip setup sits top-right on every step.

---

## 10. Accessibility

- Text 4.5:1, meaningful boundaries 3:1, focus ring 2 px in gold with a
  2 px gap.
- Every action is reachable by keyboard; Ctrl+K reaches everything.
- Hit targets at least 32 × 32.
- Colour never carries meaning alone: status has an icon or words.
- Respect the system's reduced-motion and text-size settings.

---

## 11. Checklist for any change

- [ ] Uses tokens from this file (colour, space, radius, type). No new values.
- [ ] Popovers and menus have no border.
- [ ] One accent, one playful moment, per screen.
- [ ] All states: rest, hover, pressed, focus, disabled, loading, empty, error.
- [ ] Copy is sentence case, plain, and as short as it can be.
- [ ] Checked in light and dark, at 16 px icon size where relevant.
