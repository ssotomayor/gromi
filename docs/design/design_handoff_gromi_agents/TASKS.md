# Tasks: Agents dialog redesign

Work top to bottom. Paths are from `client/src/` unless they say otherwise. Commit after each task.

## 0. Groundwork
- [x] Read `README.md`, open `Agents.dc.html`, and read its notes columns and captions. *(No browser in the devcontainer: read from its text and markup.)*
- [x] List every field, button and message in `features/agents.rs` (`AgentsDialog`, `AgentFields`, `TryIt`, `LookFields`, `AgentEditor`, `ServerAgentEditor`) at the bottom of this file. It's the checklist for README rule 1.
- [x] Copy `agent-gnomes/` to `client/assets/brand/agent-gnomes/` and load `palettes.json`. *(Copied here; loaded by `agents::gnome` in task 1.)*

## 1. Default gnomes
- [x] A `default_gnome` helper: pick a colour not yet used by this person's agents, at random, and cycle through all nine before repeating. Add tests. *(`agents::gnome::pick`; `agent_editor::default_gnome` counts my agents and, for the operator, the server's. Past nine it picks among the least worn.)*
- [x] On create with no uploaded picture, store that colour's PNG as the agent's picture, and a hat-to-headset gradient as its banner. *(`LookDraft::resolved`, for both kinds and the FFI. A worn gnome is recognised by its hash, so editing one shows its swatch again. An older agent with no picture gets a gnome the next time it is saved, since clearing now always brings one back.)*
- [x] In `LookFields` and the new identity header, show the gnome, nine colour swatches, an upload button, and Clear, which brings the gnome back.

## 2. List column and entry points (1a, 1d)
- [x] Left column: "On this device" and "On this server" groups. Each row shows the agent's picture with a status dot (online or paused), its name, and provider · model (or "2 guilds" for server agents). The selected row is highlighted. *(The dot is grey while paused; a picture that is not a gnome is read from disk once per list change. The status is also in the row's text, for screen readers.)*
- [x] Empty groups show one line saying what will appear there. The server group only shows for the operator (README open question 4).
- [x] One **New agent** button. For the operator it opens a menu (On this device / On this server, marked Operator); for everyone else it goes straight to the device form.
- [x] **1a empty state:** a headline with three gnomes, one sentence, and two cards that start each kind of agent. *(Shown whenever nothing is picked, not only with no agents, so both kinds stay one click away and their explanations stay reachable.)*

## 3. The form (1b, 1c)
- [x] **Identity header:** picture with upload, name (focused on open), colour swatches, and the where-it-runs chip.
- [x] **Personality:** instructions, plus the optional chips (README open question 1). *(Default applied: chips built, texts in i18n; a chip appends its sentence once and never replaces.)*
- [x] **Model:**
  - provider cards from `Preset::ALL`, filtered as in README rule 2
  - Model with a **Models** button, which is today's List
  - API key (masked, with a show toggle) and the line saying where the key is kept
  - Address for Ollama and Custom address  - Address for Ollama and Custom address *(Rule 1 over rule 2: these two kept an optional API key field before, for an OpenAI-compatible server that wants one, so it stays below Address, marked optional. `needs_key()` presets show it beside Model.)*

  - Command and both warnings for Coding agent
  - the disclosure banner, using `disclosed()`
- [x] **Budget:** steppers for questions per person per hour and tokens per day, plus tokens per guild per day for server agents, and the "about N answers a day" line. *(Steppers: ±1 and ±10,000; typing is clamped to the floor on leaving the field and again on save. N is tokens ÷ 2,000 rounded to tens, and to the unit below ten. Tokens per guild per day now shows whether or not the agent is offered.)*
- [x] **Device agents:** a Direct messages section with the "Answer my direct messages" switch and a folding "Also answer these people" list. *(The fold shows while the switch is on, and starts open when the list has keys.)*
- [x] **Server agents:** "Where it's available", with guild checkboxes (only guilds you manage), and "Offer it to other guilds' admins" as a switch. *(Member counts show only when the member list holds that guild's members.)*
- [x] **Profile card:** banner drop area, bio, and the line about guilds giving it their own look. *(Drop works like the chat's: a file dropped on the banner opens the crop.)*
- [x] **Right column:** a live profile-card preview (name, picture, banner, bio, AGENT badge, disclosure), and **Try it** below it. *(Try it shows the reply's tokens and time, which the harness already returns.)*
- [x] **A pinned bottom bar:** a hint on what's missing, Cancel, and Create (Save when editing). *(The hint is `problem()`, or the error after a failed save; for a new server agent, the line about the key.)*

## 4. An agent's page (1d)
- [x] Header with picture, name, status chip, provider · model · where it runs, and Message it, Pause / Resume and Edit. *(Message it shows only while the agent answers DMs, and opens a DM with its key. A server agent has Edit only: Pause was never a server-agent action.)*
- [x] Usage tiles and a budget bar (README open question 3), with a reset note. *(Default applied: the runner counts tokens, not answers, so no answers tile. Its ledger already counted them; `Ledger::spent` now reads it and the service keeps each run's ledger, so a restarted run starts from zero. The bar is the busiest place against its daily budget, because the budget is per place. A server agent's runner is on the server and nothing carries its count, so its page shows its budgets, not usage.)*
- [x] **Where it answers:** each guild or DM with its access summary and **Stop here**. *(DMs: "Only you" or "You, and N people you added"; Stop here turns DMs off. A server agent lists its guilds, and Stop here saves it without that guild.)*
- [x] A Delete area at the bottom, with today's explanation text, and **Delete for good** after a confirm. *(Server agents had no explanation text; they say what the server does on delete.)*

## 5. Android
- [x] `ui/agents/AgentsSheet.kt` and `AgentFields.kt`: the same sections in the same order, provider cards in a 2-column grid, default gnomes from the same PNGs (in `res/drawable-nodpi`), and the same default-colour logic (share it if the logic is shared). No Coding agent and no Forja 50 on Android. *(The phone shows the list, or one agent in its place, and back returns to the list. The form uses the desktop's sections and order, with the preview and Try it below it and a pinned Cancel / Create bar. The colour is picked by the core, so both apps share one picker. The cards are the core's `Preset::offered` list, which never gives a phone Coding agent or Forja 50. The banner gradient comes from the core too (`agent_gnomes`), so no colour is written in Kotlin. Chips, the answers-a-day figure, today's tokens per place and Stop here for DMs and a server agent's guilds go through the FFI. New agent asks where it runs inline, since a phone has no anchored menu here. Not compiled here: this machine has no Android build output for the Kotlin type-check, so CI's `android-native` job is the first compile.)*

## 6. Finish
- [ ] Go through the Section 0 list: every item is reachable.
- [ ] Every new string has ES, PT, ZH and JA in `client/locales/messages.json` (and Android `i18n/Strings.kt`).
- [ ] Check it in the Burrow and Meadow themes, at the smallest window size, and at the largest text size.

## Section 0 list (fill in)

Every item below is in today's `features/agents.rs`; each is ticked in section 6 once it is reachable again.

**`AgentsDialog`**
- [ ] Title "Agents"; ✕ Close; a click on the backdrop closes
- [ ] An operator's client sends `FetchServerAgents` on open
- [ ] "On this device" group (label shown to operators): each agent's light, name and model
- [ ] "On this server" group with the Server-owner badge, operators only: online/busy light, name, model
- [ ] New agent; New server agent (operators only)
- [ ] Intro: what an agent is; runs on this device with your key, added from Integrations; operators can run agents inside the server

**`AgentFields`** (both kinds)
- [ ] Name (32 characters at most)
- [ ] Instructions, placeholder "Who it is and how it should answer."
- [ ] Provider from `Preset::offered(on_device)`; a switch resets address and model and clears the model list; Forja clears the typed key
- [ ] Coding agent: Command (placeholder path) and both warnings
- [ ] Forja 50: `provider::instructions()` in place of Model
- [ ] Model with List (fills the model suggestions from the provider)
- [ ] Address when `editable_address()`
- [ ] API key (masked) for every preset but Coding agent and Forja, with `key_placeholder` / `server_key_placeholder`
- [ ] Questions per person per hour (at least 1)
- [ ] Tokens per day (at least 1,000, step 1,000)
- [ ] Disclosure: "Members are told that what it reads is sent to {0}." from `disclosed()`
- [ ] The error line

**`TryIt`**
- [ ] "Try it"; question field ("Ask something, as if you mentioned it"); Enter or Send asks; the reply; disabled while busy

**`LookFields`**
- [ ] "Picture, banner and bio"; picture and banner previews
- [ ] Picture… (square crop) and Clear picture
- [ ] Banner… (banner crop) and Clear banner
- [ ] Bio (`MAX_BIO_CHARS`), placeholder "Bio on its profile card…"
- [ ] The picker's note (too big, unreadable)
- [ ] "Every guild shows these unless it gives the agent a look of its own in Integrations."

**`AgentEditor`** (on this device)
- [ ] "Answer my direct messages"
- [ ] "Others it answers, one key per line" (npub1… placeholder) and its help line, while DMs are on
- [ ] Create / Save, disabled while busy, through `prepare` and `commit`
- [ ] Message it (saved, answers DMs): opens the DM and closes the dialog
- [ ] Pause / Resume
- [ ] Delete → Delete for good, and "Its keys are erased from this device. Guilds that installed it keep it until an admin uninstalls it."
- [ ] Try it
- [ ] "Where it runs": "Nowhere yet. Open a guild's Integrations to add it there."; the DM row (light, label, status); each server (light, label, status, Stop here)

**`ServerAgentEditor`** (on this server)
- [ ] "Runs inside this server, so it stays online when your app is closed. The server keeps its key and never sends it back."
- [ ] Status line with its light (`server_status`)
- [ ] The same fields and look; the look is sent only when it changed; the typed key is cleared after Save
- [ ] "Guilds": a checkbox per guild I manage; "Only guilds you manage are listed." when there are none
- [ ] "Offer it to other guilds' admins"
- [ ] "Tokens per guild per day (0 for no limit)"
- [ ] Create / Save; Delete → Delete for good
- [ ] Try it (asks for the key typed here, the server's never comes back)
