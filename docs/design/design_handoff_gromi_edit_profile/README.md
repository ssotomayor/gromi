# Handoff: Edit profile redesign

Brief for a coding agent working unattended. Read this file once, then work through `TASKS.md` from top to bottom. Tick each box as you finish it. If something is blocked, apply the default in **Open questions**, note it in `TASKS.md`, and move on.

## Overview
This redesigns the **Edit profile** dialog on desktop. The dialog is `ProfileEditor` in `client/src/features/profiles.rs`, using `client/src/profile_editor.rs`, plus the two DM file pickers in `features/connect.rs` (emoji server) and `features/dm_images.rs` (encrypted images).

It uses the same frame as the redesigned Agents dialog (`design_handoff_gromi_agents/`):
- a header
- a scrolling form on the left
- a live **"How others see you"** profile card on the right
- Cancel and Save pinned at the bottom

If the Agents dialog is already built, reuse its dialog frame, section, switch and preview-card components. Otherwise, build them here so Agents can reuse them.

The behaviour doesn't change. Saving still goes through `save_profile`: rename if the name changed, save this device's copy, publish to Nostr, tell the server.

## About the design file
`Edit Profile.dc.html` is a **design reference made in HTML**, not code to copy. Open it in a browser with `support.js` next to it. Its notes columns and screen captions are part of the spec.

- **2a, as it opens:**
  - **identity block:** the banner with Change banner and a remove button on it; the picture overlapping the banner, with a camera button; display name beside it; "Remove picture" and the file limits underneath
  - **sections:** Status, About you, Badges, Saved emoji, Files in direct messages (folded to two rows)
  - **footer:** Save disabled
- **2b, mid-edit:**
  - status set to Away with a custom status
  - the preview switched to "In DMs"
  - a saved emoji hovered, showing its remove button
  - Files in direct messages open
  - "Unsaved changes" in the footer

The mock uses the Burrow theme. Use the app's theme variables, never hex values, and the app's icons in place of Material Symbols.

## Rules
1. **No behaviour removed:**
   - display name (and its note), picture and banner, each with **choose → crop** (`image_editor`, `CropShape::Square` / `Banner`) and remove
   - status: Online, Away, Do not disturb
   - custom status, bio
   - **"Show a crown on guilds I own"** (only if the person owns a guild) and **"Show that I run this server"** (only if they're the operator), with the same conditions as now
   - saved emoji: show, remove, and the help text
   - **Emoji in DMs** server: choose, Off, Add, remove a custom one
   - **Encrypted DM images** file server: choose, Off, Add
   - `IMAGE_HELP` limits, Cancel, Save
2. **Live preview:** the right-hand card shows the draft as it's edited: banner, picture, name, status dot and custom status, bio. Its **In [guild name] / In DMs** switch only changes the preview:
   - **In the guild:** roles, rank and XP, and the crown or server icon when switched on and applicable
   - **In DMs:** no roles and no badges

   Reuse the real profile-card component if you can, fed by the draft.
3. **Save:**
   - disabled until the draft differs from what's saved
   - while there are unsaved changes, the footer shows "Unsaved changes"
   - closing (×, Esc, clicking outside) with unsaved changes asks "Discard changes?" with Keep editing and Discard
4. **Files in direct messages:**
   - folded by default, showing each setting's current value (the host, or "Off")
   - opening it shows today's explanation text, the picker and the Add field for each
5. **i18n:** every new string goes through `crate::i18n::text`, with ES, PT, ZH and JA in `client/locales/messages.json`. Reuse today's strings where the wording stays the same.
6. **Accessibility:**
   - every field has a visible label
   - status options are a radio group, badges are switches with `role="switch"`
   - icon-only buttons have `aria-label`
   - focus stays in the dialog, and returns to whatever opened it
7. Keep tests passing. Add a test for "has unsaved changes" (the draft against what's saved). Commit after each task.

## Open questions with defaults (apply the default; don't block)
1. **The custom status emoji button** is new. It opens the usual emoji picker and inserts the emoji at the cursor. If that picker can't be embedded here easily, leave the button out and note it.
2. **The preview's guild context** uses the guild that's open. With no guild open, the switch is hidden and the preview shows the DM view.
3. **Dialog size:** 1060×704 in the mock, at most 92% of the window. Below about 960px wide, the preview moves under the form.
4. **Android** (`ui/profile/ProfileEditor.kt`, `SavedEmojiSection.kt`): apply the same section order and labels in a later pass. Not in this handoff, so leave it unless it's trivial.

## Files
- `README.md`, `TASKS.md`: this brief and the checklist.
- `Edit Profile.dc.html` + `support.js`: the design.
