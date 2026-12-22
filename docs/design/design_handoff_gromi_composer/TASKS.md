# Tasks: Stickers and text formatting redesign

Work top to bottom. Paths are from `client/src/`. Commit after each task.

## 0. Groundwork
- [x] Read `README.md`, open `Composer.dc.html`, and read its notes and captions.
- [x] At the bottom of this file, list every action, string and error in `StickerPicker` (`features/chat_tools.rs`) and in the composer's format bar and hint line (`features/chat.rs`). It's the checklist for README rule 1.
- [x] Check which shared components exist from earlier redesigns (dialog frame, buttons, menu, confirm) and reuse them.

## 1. Stickers
- [x] **Picker (1a):**
  - header with New sticker for managers
  - search
  - 4-column grid with names
  - ⋯ menu with Copy name and Delete sticker (with confirm)
  - keyboard (README rule 3)
  - footer hints
- [x] **Empty state (1b)** for managers and for others.
- [x] **New sticker dialog (2a–2c):**
  - drop area and choose
  - crop with today's `ImageEditor`, then the filled state with Crop and Change
  - name with counter
  - size meter against `max_sticker_bytes`
  - the too-big alert, which disables Add
  - In chat preview
  - Add creates the sticker and returns to the picker with it focused
- [x] Remove the old add row and the × delete buttons from the picker.

## 2. Formatting
- [x] Move the format bar inside the composer as its top row (3a/3b), with groups, tooltips with shortcuts, and the Markdown chip / markdown-off note.
- [x] Active state and toggling off (README rule 4). Add tests for the detection with nested and adjacent marks.
- [x] Markdown group: Heading, Quote, Code, Link, List (README rule 5), shown only where markdown is on.
- [x] Selection bar (3c, README rule 6).
- [x] New shortcuts (Open question 1).
- [x] Shorten the hint line.

## 3. Finish
- [x] Go through the Section 0 list: everything is still reachable and works.
- [x] New strings have ES, PT, ZH and JA.
- [ ] Check it in Burrow and Meadow, in a narrow chat panel, with the largest text size, and with keyboard only.
  - Not looked at: the build container has no browser or display. Done there: contrast of the new colours computed for both themes; sizes follow `--ui-scale`; the keyboard paths and the bar's edits are covered by `client/tests/{sticker_grid,composer_format,chat_composer}.cjs`.

### Decisions
- Shortcuts: none of the new ones clashes with an app shortcut, so all are in. ⌘K works only where markdown is on, and on a Mac Control+K keeps deleting to the end of the line.
- The selection bar shows Link only where markdown is on (rule 5 over frame 3c).
- "Or type \*\*bold\*\*…" moved from the hint line to the T button's tooltip.
- Code over several lines that start with a list or quote mark takes the first line's mark into the block.
- Sticker KB are 1000 bytes, as in the server's limit; the size rounds up and the limit down.

## Section 0 list (fill in)

Written against the code before the redesign (master `74761b6a`).

### `StickerPicker` (`features/chat_tools.rs`)

| Kind | Today |
|---|---|
| Shown | only in a guild channel whose server has `server_chat_tools`; never in a DM |
| Button | "Stickers" (`ToolButton`, `STICKER`), tip above, `aria-pressed`; toggles, and opening closes Emoji, GIF and Attach |
| Close | ×, "Close"; a press outside picker and button (`use_dismiss`); sending; a sent message (`clear_text`) |
| Fetch | `FetchGuildStickers` on open, once per guild and session (`readies`), again when the list is not held |
| Send | click a sticker → `SendSticker { channel_id, sticker_id }`, closes; the draft stays |
| Tile | the picture, or its name while the picture is loading; `title` `:name:` |
| Delete | ×, "Delete sticker", `Permission::ManageEmojis` only → `DeleteGuildSticker`, no confirm |
| Add row | `ManageEmojis` only: preview, name (max 32, Enter does not submit the message), "Image…", "Add" (needs both) → `CreateGuildSticker`, clears the row |
| Pick | `file_dialog::pick_file`, `STORED_IMAGE_EXTENSIONS`, then `chat_image::attach_file` with `CropShape::Sticker.input_limit()`; cancelling the dialog changes nothing |
| Crop | `ImageEditor`, `CropShape::Sticker`, in a manual popover (trap 22); "Use as is" when the original fits `max_sticker_bytes` |
| Strings | "Stickers", "Close", "No stickers yet.", "Delete sticker", "New sticker name", "Image…", "Add", "Image" (dialog filter) |
| Errors | a picture that cannot be read or decoded (`attach_file`), a file dialog failure, "That sticker is over this community's {0} KB limit. Zoom in or choose a smaller image."; the server's own (name, duplicate or 128 stickers, permission, size) as the app's error toast |

### Format bar and hint line (`features/chat.rs`, `Composer`)

| Kind | Today |
|---|---|
| T button | "Text formatting", `aria-pressed`, keeps the field's focus; toggles the bar |
| Bar | `role="toolbar"`, "Text formatting"; "Bold", "Italic", "Underline", "Strikethrough", "Spoiler: hidden until pressed" (reads "Spoiler"); a press never takes the selection |
| Wrapping | `**`, `*`, `__`, `~~`, `\|\|` around the selection or caret, which stays inside (`FORMATS`, `wrap`) |
| Shortcuts | ⌘/Ctrl+B, I, U; none with Shift or Alt |
| Context menu | right-click a selection: Bold, Italic, Underline, Strikethrough, Spoiler (`text-menu.js`, through the composer's `format`) |
| Hints | "Enter send", "Shift+Enter new line", ":name for emoji", "{0}B bold · {0}I italic · {0}U underline" with "Or type \*\*bold\*\*, \*italic\* and \_\_underline\_\_"; hidden on a phone |
| Markdown | "Markdown on" with "Headings, lists, quotes, code and links render here", only where the channel has markdown |
| Errors | none |

### Reused from earlier redesigns

`form_kit`: `KitStyle`, `DialogHead`, `DiscardPrompt` (its frame, for the delete confirm), `.dxf-kit-*`; `.dxf-menu-item`; `dxf-cta` / `dxf-btn-quiet` / `dxf-btn-danger`; `focus`, `dismiss`; Create channel's wait for the server's answer.
