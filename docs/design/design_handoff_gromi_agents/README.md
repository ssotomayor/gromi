# Handoff: Agents dialog redesign + default agent gnomes

Brief for a coding agent working unattended. Read this file once, then work through `TASKS.md` from top to bottom. Tick each box as you finish it. If something is blocked, apply the default in **Open questions**, note it in `TASKS.md`, and move on.

## Overview
This redesigns the **Agents** dialog on desktop (`client/src/features/agents.rs`, Dioxus):
- the empty state
- the new-agent form, for an agent on this device and one on this server
- an agent's own page
- a single **New agent** button that asks where the agent should run

Every new agent also gets a **default gnome picture** in one of nine colours. Android's `ui/agents/AgentsSheet.kt` and `AgentFields.kt` get the same structure and the same default gnomes at the end (TASKS section 5).

The behaviour doesn't change: same fields, same providers, same rules. Only the layout, the wording, the order and the default look change.

## About the design file
`Agents.dc.html` is a **design reference made in HTML**, not code to copy. Open it in a browser with `support.js` next to it. Read its three notes columns and every screen caption: they're part of the spec. Its screens:

- **1a, no agents yet:**
  - one sentence on what an agent is
  - two cards: "On this device" and "On this server"
  - the server card, and the server group in the list, only for people who run a server
- **1b, new agent on this device:**
  - identity header: gnome picture, upload button, name, a row of nine gnome colours, and a "Runs on this device" chip
  - sections: Personality, Model (provider cards), Budget, Direct messages, Profile card
  - a right column with a live profile-card preview and **Try it**
  - a pinned bottom bar with Cancel and Create
- **1c, new agent on this server:** like 1b, but:
  - Direct messages becomes **Where it's available**: guild checkboxes, plus "Offer it to other guilds' admins" as a switch
  - an extra Budget field: tokens per guild per day
  - no Forja 50 or Coding agent cards
- **1d, an agent's page:**
  - header with Message it, Pause and Edit
  - today's token use against the budget
  - **Where it answers**, with Stop here on each place
  - Delete set apart at the bottom
  - the **New agent** menu open (On this device / On this server)

The mock uses the Burrow theme. Use the app's theme variables (`var(--…)`), never hex values, so it works in every theme. Use the app's own icons (`features/icons.rs`) where the mock uses Material Symbols.

## Rules
1. **No behaviour removed.** Every field, check and message in today's `AgentFields`, `AgentEditor`, `ServerAgentEditor`, `TryIt` and `LookFields` stays, though it may move. That includes:
   - the Coding agent's **Command** field and both warnings
   - the **Address** field for Ollama and Custom address
   - the "Others it answers, one key per line" list
   - Pause and Resume, Delete and "Delete for good"
   - "Where it runs" with Stop here
   - the disclosure text
2. **Providers** come from `Preset::ALL` and its rules (`agents/store.rs`):
   - **Forja 50** is shown only on Windows and only for agents on this device.
   - **Coding agent** is desktop only, for agents on this device, and its creator is the only one who can trigger it.
   - `needs_key()` decides whether the API key field shows.
   - `editable_address()` decides whether the Address field shows.
   - `disclosed()` produces the "Sends what it reads to …" text.

   Don't hard-code that list in the UI.
3. **Default picture:** when an agent is created without an uploaded picture, it gets the PNG for the gnome colour shown in the editor. That colour is picked at random when the form opens, from the colours not yet used by this person's agents (all nine before any repeat). Pressing a colour swatch changes it. Uploading a picture replaces it, and clearing the picture brings the gnome back. The default banner is a gradient of that gnome's hat and headset colours (`palettes.json`).
4. **i18n:** every new string goes through `crate::i18n::text`, with ES, PT, ZH and JA added to `client/locales/messages.json`.
5. **Accessibility:**
   - real buttons and labelled inputs
   - provider cards as a radio group
   - switches with `role="switch"`
   - the dialog traps focus, closes on Esc, and returns focus to whatever opened it
6. Keep tests passing, and add tests for the default-gnome picker (no repeats until all nine are used) and for which provider cards show (device or server, Windows or not). Commit after each task.

## Default gnomes
In `agent-gnomes/`:
- `agent-gnome-<name>.svg`: the source drawing for each of the nine
- `agent-gnome-<name>.png`: 512×512 on a cream background, already fitting a circular crop. This is what gets stored as the agent's picture.
- `palettes.json`: name, hat, headset, ears and eyes colours, and file name

The nine: Bluebell, Violet, Toadstool, Seafoam, Soot, Ember, Blossom, Sky, Wine. Put them in `client/assets/brand/agent-gnomes/`, and in Android's resources for task 5.

## Open questions with defaults (apply the default; don't block)
1. **Instruction chips** ("Short answers", "Summarises the channel", …): build them. Pressing one adds a sentence to Instructions and never replaces what's there. Keep the chip texts in i18n.
2. **"About N answers a day"** under Budget: compute it as tokens per day ÷ 2,000, rounded to tens.
3. **Usage on an agent's page** (tokens today, answers today): show whatever the agent runner already counts. If it doesn't count answers, show tokens only and leave out the answers tile.
4. **Who sees the server parts:** anyone who isn't the operator of the connected server sees neither the server card, the server group, nor the "On this server" menu option. Then New agent goes straight to the device form.
5. **The dialog is 1180×700 in the mock.** It should be at most 92% of the window in each direction. Below about 1000px wide, the preview column moves under the form.

## Files
- `README.md`, `TASKS.md`: this brief and the checklist.
- `Agents.dc.html` + `support.js`: the design.
- `agent-gnomes/`: 9 SVGs, 9 PNGs, `palettes.json`.
