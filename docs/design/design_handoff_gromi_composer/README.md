# Handoff: Stickers and text formatting redesign

Brief for a coding agent working unattended. Read this file once, then work through `TASKS.md` from top to bottom. Tick each box as you finish it. If something is blocked, apply the default in **Open questions**, note it in `TASKS.md`, and move on.

## Overview
Two parts of the desktop message composer are redesigned:

1. **Stickers**:
   - The picker becomes a picker only.
   - Adding a sticker moves to its own **New sticker** dialog.
   - Code: `StickerPicker` in `client/src/features/chat_tools.rs`.
2. **Text formatting**:
   - The format bar moves inside the composer.
   - It gains shortcuts and an active state.
   - In markdown channels it gets a Markdown group.
   - Selecting text shows a small bar of formats above the selection.
   - Code: the `format_bar` / `show_format` toolbar and the `FORMATS` script in `client/src/features/chat.rs`, and the composer hint line under it.

It uses the same look as the redesigned Agents, Edit profile and Guild settings dialogs. Reuse their dialog frame, button, chip and menu components if they exist.

## About the design file
`Composer.dc.html` is a **design reference made in HTML**, not code to copy. Open it in a browser with `support.js` next to it. Its notes columns and the caption under each frame are part of the spec.

Frames:

**1a. Sticker picker.** A popover anchored above the composer's Stickers button (about 460px wide). The Stickers button is pressed while it's open.
- **Header:** "Stickers", the guild name, **New sticker** (only with `Permission::ManageEmojis`), and ×.
- **Search:** "Find a sticker", filtering by name.
- **Grid:** 4 columns. Each tile is the sticker at about 72px with its name under it.
- **Hover or focus** shows ⋯ for managers. The ⋯ menu has Copy name and Delete sticker.
- **Footer hints:** Click or Enter sends it · Arrows move · Esc closes.

**1b. Picker, no stickers yet:**
- A picture, "No stickers here yet", and a one-line explanation of what stickers are.
- Managers get **Add the first sticker**.
- Others get "Someone who can manage emoji and stickers can add them."

**2a. New sticker, choose a picture.** A 720px dialog: "New sticker / for <guild>".
- **Left:** a drop area, "Drop a picture here or choose one". Help: "PNG, JPEG, GIF or WebP. You'll crop it to a square next."
- **Right:**
  - Name: max 32, with a counter.
  - Help: "Shown when someone hovers it, and used to find it in search."
  - An empty "In chat" preview.
- **Footer:** "Everyone in this guild can send it.", Cancel, and Add sticker (disabled).

**2b. New sticker, ready:**
- **Left column:**
  - The cropped sticker on a checkerboard.
  - **Crop**, which reopens today's `ImageEditor` with `CropShape::Sticker`, and **Change**, which picks another picture.
  - The size: "160 × 160" and "84 KB / <limit>", with a meter.
- **Right column:**
  - The "In chat" preview shows the sticker as a message from you.
- **Add sticker:**
  - It is enabled once there's a picture and a name.
  - It sends `CreateGuildSticker`, closes the dialog, and returns to the picker with the new sticker focused.

**2c. New sticker, too big:**
- The meter and frame turn red.
- An alert reads "Too big for this server (312 KB of 256 KB). Crop in closer, or choose a smaller picture."
- Add stays disabled.
- The limit shown is the server's `file_policy().max_sticker_bytes`, not a fixed number.

**3a. Formatting bar in a markdown channel.** The bar is the composer's top row, inside its border, and the T button is pressed. Its groups:
- B, I, U, S
- Spoiler (eye icon + label)
- Markdown only: Heading, Quote, Code, Link, List
- On the right, a "Markdown" chip, whose tooltip is today's "Headings, lists, quotes, code and links render in this channel".

Each button's tooltip shows its name and shortcut. A button is pressed (lit) while the cursor or selection is inside that format.

**3b. Formatting bar with markdown off.** Only B, I, U, S and Spoiler. On the right: "Bold, italic and underline work everywhere".

**3c. Selecting text.** With the bar closed, a non-empty selection in the composer shows a small floating bar above the selection: B, I, U, S, Spoiler, Link.

**Composer hint line (all frames).** It now reads "**Enter** to send · **Shift+Enter** new line · **:name** for emoji", in the body font with the keys in semibold. The markdown note is no longer in this line; it's the chip in the bar.

The mock uses the Burrow theme. Use the app's theme variables, never hex values, and the app's icons in place of Material Symbols. The gnome and emoji stickers are placeholders.

## Rules
1. **No behaviour removed.**
   - **Stickers:**
     - Fetching stays as today: `FetchGuildStickers` on open, re-fetched per session.
     - Sending: `SendSticker`, which closes the picker.
     - Deleting: `DeleteGuildSticker`.
     - Creating: `CreateGuildSticker`.
     - Picking a picture: `file_dialog::pick_file` with `STORED_IMAGE_EXTENSIONS`, then `chat_image::attach_file` with `CropShape::Sticker.input_limit()`.
     - Cropping: `ImageEditor`, including its "use original" option when the original fits.
     - Keep today's errors, "No stickers yet." (reworded), and the "over this community's {0} KB limit" message.
     - The top-layer popover trick for the crop (the comment "trap 22") must keep working inside grid panels. The New sticker dialog needs the same treatment.
   - **Formatting:** the same wrapping for b, i, u, s and spoiler as today's `FORMATS`, the same titles, and the `role="toolbar"` and `aria-label`. Today's hint strings can be reworded; keep their catalogue entries if they're still used anywhere.
2. **Delete asks first.** Delete sticker opens a small confirm, "Delete :{name}:?", with Delete and Cancel. There is no more one-click × on tiles.
3. **Picker keyboard:**
   - Focus starts in search.
   - Down moves into the grid. Arrows move between tiles, and Enter sends.
   - The ⋯ menu opens with Shift+F10 or the context-menu key.
   - Right-clicking a tile opens the same ⋯ menu.
   - Esc closes the picker and returns focus to the Stickers button.
4. **Formatting active state.**
   - Work out which formats surround the caret or selection from the marks in the composer text: `**`, `*`, `__`, `~~`, `||`.
   - Pressing a lit button removes those marks instead of adding more.
5. **New Markdown group** (only where `channel.markdown` is true):
   - Heading puts `# ` at the start of the line.
   - Quote puts `> ` at the start of each selected line.
   - Code wraps the selection in `` ` ``, or in a fenced block if it spans several lines.
   - Link wraps it as `[selection](|)`, with the caret where the URL goes.
   - List puts `- ` at the start of each selected line.
6. **Selection bar** (3c):
   - Shows after the selection settles (about 150 ms), above it, inside the window.
   - Hides when the selection is empty, on Esc, on click elsewhere, or while the full bar is open.
   - Its buttons do the same as the full bar's.
7. **i18n:** every new string goes through `crate::i18n::text`, with ES, PT, ZH and JA in `client/locales/messages.json`.
8. **Accessibility:**
   - The picker is a dialog with a `listbox` of options, and each tile's label is "Send sticker {name}".
   - Tooltips also show on keyboard focus.
   - Format buttons use `aria-pressed`.
   - Hover-only things (⋯) also show on focus.
9. Keep tests passing. Commit after each task.

## Open questions with defaults (apply the default; don't block)
1. **Shortcuts:** ⌘B, ⌘I and ⌘U as today. New ones: ⌘⇧X strikethrough, ⌘⇧S spoiler, ⌘K link, ⌘⇧F toggles the bar. If any clashes with an existing app shortcut, drop the new one and leave its tooltip without a key.
2. **Sticker names:** keep today's rules (max 32). Show the server's error inline if a name is rejected.
3. **Copy name** copies `:{name}:`.
4. **Picker size:** 460px wide, at most 70vh tall, with the grid scrolling. Below about 520px of composer width, use 3 columns.
5. **Android:** not in this handoff.

## Files
- `README.md`, `TASKS.md`: this brief and the checklist.
- `Composer.dc.html` + `support.js`: the design.
