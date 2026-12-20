# Handoff: Guild settings and Create channel redesign

Brief for a coding agent working unattended. Read this file once, then work through `TASKS.md` from top to bottom. Tick each box as you finish it. If something is blocked, apply the default in **Open questions**, note it in `TASKS.md`, and move on.

## Overview
This redesigns the **Guild settings** dialog on desktop, all seven `GuildTab`s: Overview, Access, Roles, Moderation, Leveling, Emoji and Soundboard. The code lives in:
- `client/src/features/guild_settings.rs`: `GuildSettingsDialog`, `AuditLog`, `ByKeyModeration`, `RulesEditor`, `EmojiSettings`
- `client/src/guild_settings_form.rs`: draft, dirty tracking (`changes.dirty()`, `changes.unsaved(tab)`), `audit_shown`
- `client/src/features/guild_leveling.rs`: the Leveling tab
- `client/src/features/roles.rs` and `role_admin.rs`: the Roles tab
- `client/src/features/soundboard.rs`: the guild-settings Soundboard section (Add sounds flow)
- `client/src/ffi/guild_settings.rs`: the actions

It uses the same dialog look as the redesigned Agents and Edit profile dialogs (`design_handoff_gromi_agents/`, `design_handoff_gromi_edit_profile/`). Reuse their dialog frame, card, switch, button and chip components if they exist. Otherwise build them shared.

**The behaviour doesn't change.** What saves with Save and what applies at once stays exactly as it is today. This redesign only makes the difference visible.

It also turns **Create channel** into a dialog (frames 8a–8c). Today `CreateChannelForm` in `client/src/features/channels.rs` opens inline under the guild banner, from the guild menu's Create channel (`features/workspace_menus.rs`, `create_channel`).

## About the design file
`Guild Settings.dc.html` is a **design reference made in HTML**, not code to copy. Open it in a browser with `support.js` next to it. Its notes columns and the caption under each frame are part of the spec.

Frames:
1. **Overview:** name and description in one card, and icon and banner in another, with the icon overlapping the banner. Change and remove buttons sit on each picture. On the right, a live preview of the guild in the channel list and in browse or invites.
2. **Access:**
   - "Who can find it" (Public / Private) as two choice cards.
   - The invite code shown large, with Copy and New code (= Rotate), marked "Applies at once".
   - "What new members must do" as four choice cards: join freely, accept rules, solve a challenge, rules and challenge.
   - A gold warning with **Write rules** when the choice needs rules and none are written.
   - Lockdown as a red switch row.
3. **Roles:**
   - Member list order on top-left.
   - Under it, the role list: drag handle, colour dot, name, and "N permissions · N members". The selected role is highlighted.
   - The right side is the selected role's editor: name, colour swatches, the base-permissions line, and the permissions as switches in four groups (Channels and messages, Members, Voice, Guild). **Owner only** badges sit on Manage roles and Manage guild.
   - A footer with the member count, Delete role and Save role.
   - **New role** opens the same editor, empty, with Create role.
4. **Moderation:**
   - Retention as a stepper (days), with a "Keep as long as the server allows" switch meaning blank.
   - Kick or ban by key.
   - Bans.
   - The audit log as a table: who, icon, readable action with target, details, time ago. It has an action filter and Load more.
5. **Leveling (5a with unsaved changes, 5b scrolled down to ranks and the announcement):**
   - The master switch.
   - "Earned by" with steppers.
   - "Earned in" with Every channel / Only these and channel chips.
   - **Ranks:** a count (12/20), a colour bar of all ranks, and rows of number, XP, name, emoji, colour and remove.
   - **Level-up announcement:** channel select, template, buttons that insert `{user} {level} {rank} {rankEmoji}`, and a live preview.
   - The floating unsaved bar and the gold dot in the menu.
6. **Emoji:**
   - A count meter in the header.
   - A drop zone / Choose images.
   - Search.
   - A 6-column grid of tiles. Hovering a tile shows Rename and Remove, plus who added it and when.
7. **Soundboard (full):**
   - A count meter.
   - A red "full" banner, with Add sounds disabled.
   - Search.
   - A 3-column grid: play/stop, emoji, name, length and who added it, and ⋮ (Rename, Change emoji, Remove).

8. **Create channel** (8a text, 8b voice, 8c divider): an 860px dialog.
   - **Header:** "Create a channel", the guild name under it, and ×.
   - **Kind:** three cards, Text, Voice and Divider. Text is the default.
   - **Name field:** the label and prefix icon follow the kind (# / 🔊 / none); for a divider it reads "Divider text" and has an emoji button.
   - **Kind fields:**
     - **Text:** optional Topic.
     - **Voice:** "No limit / Up to" plus a stepper from 1 to 99.
     - **Divider:** the two styles (`Title` and `Line`), drawn as they look.
   - **Preview column:** the end of the channel list with the new item highlighted where it will land.
   - **Footer:** a hint, Cancel, and a primary button naming what it creates.

The mock uses the Burrow theme. Use the app's theme variables, never hex values, and the app's icons in place of Material Symbols. Emoji, sounds and pictures are placeholders.

## Rules
1. **No behaviour removed.** Every control, message and confirm in today's seven tabs stays reachable, including:
   - **Overview:** name required ("A guild needs a name."), description, icon and banner with crop (`ImagePickButton`), clear, and the image help.
   - **Access:**
     - private flag; invite Copy / Copied! / Rotate
     - the four join modes, each with today's description
     - `RulesEditor` (Write / Preview / Done, markdown help, `MAX_RULES_CHARS`)
     - lockdown (`panic_mode`)
   - **Moderation:**
     - retention, including the server cap text when the server sets a maximum
     - kick and ban by key with today's confirm texts
     - the bans list with Unban and Load more
     - the audit log with Load more
   - **Leveling:** everything in `guild_leveling.rs`, including the help lines (cooldown, hidden channels, rank sorting, announcement rules).
   - **Roles:**
     - member list order, with its help line
     - drag reorder
     - create, edit and delete
     - the "Only the owner can grant" rule
     - the base-permissions line
     - the "assign from the member list" tip
   - **Emoji:** add (image + name), rename, remove, the limit message and the empty state.
   - **Soundboard:**
     - the multi-file Add sounds flow (checking, per-file name and preview, "Don't add this one", Add N sounds)
     - rename, change emoji, remove
     - the limit message and the format help
2. **One frame:**
   - A header with the guild icon, "Guild settings" and the guild name under it.
   - A grouped left menu with the group headings Guild, Community and Expression.
   - Each tab gets a title and a one-line description at the top of its content.
   - Emoji shows `n/max` and Soundboard shows `n/max`, or **FULL** when at the limit.
   - Menu items are links or buttons with `aria-current` on the active one.
3. **Save model:**
   - There is **no permanent footer.** When `changes.dirty()` is true, a floating bar shows "Unsaved changes in <tab names>" with Discard and Save changes. After a save, it briefly shows "Saved." and then hides.
   - Each tab with unsaved changes gets the gold dot in the menu, as `changes.unsaved(t)` does today.
   - Tabs and controls that apply at once (Roles, member order, invite rotate, Emoji, Soundboard) show an **"Applies at once"** chip in their header or card, and never count as unsaved.
   - Closing (×, Esc, clicking outside) with unsaved changes asks "Discard changes?" with Keep editing and Discard.
   - Save stays disabled while the name is empty.
4. **Audit log:**
   - Show the actor's display name; fall back to the short key.
   - Show a readable label per action, through `crate::i18n::label` with new catalogue entries, e.g. `move_voice` → "Moved between voice channels" and `channel_access` → "Changed who can see".
   - Show the target as a channel or member name when it can be resolved (channel UUIDs → `#name` / `🔊 name`); fall back to the short ID.
   - Columns: who, icon, action, target, details, when, with small column headings.
   - Show the details, then a relative time from `AuditEntry.at_ms`, with the full date in a tooltip.
   - The filter lists the action kinds present.
5. **Roles editor:** selecting a role in the list loads it into the editor. Save role saves it (applies at once, as now). The permission count on each list row is the number of granted permissions.
6. **Search** in Emoji and Soundboard filters by name, client-side.
7. **i18n:** every new string goes through `crate::i18n::text`, with ES, PT, ZH and JA in `client/locales/messages.json`. Reuse today's strings where the wording stays the same.
8. **Accessibility:**
   - every field has a visible or `aria-label` label
   - choice cards are radio groups
   - switches have `role="switch"`
   - icon-only buttons have `aria-label`
   - hover-only actions (emoji rename and remove) also show on keyboard focus
   - focus stays in the dialog and returns to whatever opened it
9. Keep tests passing. Commit after each task.

10. **Create channel:**
    - Remove the inline `CreateChannelForm` from the channel list. The guild menu's Create channel opens the dialog instead.
    - It sends the same `CreateChannel` request: name, kind, `user_limit` (No limit = 0), `divider` style, and `topic` for text channels (already supported by the protocol).
    - Enter creates and Esc cancels.
    - The create button is disabled while the name is empty.
    - After creating, the dialog closes and the new channel is selected (text) or highlighted (voice, divider).
    - Server errors show inside the dialog.
    - The kind cards are a radio group, and the name field gets focus on open.

## Open questions with defaults (apply the default; don't block)
1. **The rank colour bar** shows one segment per rank in its colour, in threshold order, with the name as a tooltip. If ranks have no colour, use the rank-name text colour.
2. **The live preview in Overview** reuses the real channel-list header and guild card components if they can be fed the draft. Otherwise draw a simplified copy.
3. **The retention "Keep as long as the server allows" switch** on = blank (forever, or the server maximum). Off shows the stepper, starting at 7.
4. **Dialog size:** 1180×860 in the mock, at most 94% of the window height and width; each tab's content scrolls under its fixed title. Below about 980px wide, the menu collapses to icons. The Roles editor stacks under the list below about 900px.
5. **Create channel position:** new channels still go to the end, as today. Picking a position in the dialog is out of scope.
6. **Android** (`android-native/…/ui/guild/`): apply the same tab grouping and labels in a later pass. Not in this handoff.

## Files
- `README.md`, `TASKS.md`: this brief and the checklist.
- `Guild Settings.dc.html` + `support.js`: the design.
