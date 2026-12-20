# Tasks: Edit profile redesign

Work top to bottom. Paths are from `client/src/`. Commit after each task.

## 0. Groundwork
- [x] Read `README.md`, open `Edit Profile.dc.html`, and read its notes and captions.
- [x] List every control and message in `ProfileEditor` (`features/profiles.rs`), the saved-emoji section, the emoji-server picker (`features/connect.rs`) and the DM-image picker (`features/dm_images.rs`) at the bottom of this file. It's the checklist for README rule 1.
- [x] Check whether the Agents redesign's dialog frame, section, switch and preview components exist. Reuse them, or build them shared. *(They exist, private to `features/agents.rs` with `dxf-ag-*` classes. They move to `features/form_kit.rs` and `assets/form_kit.css` (`dxf-kit-*`), and Agents uses them from there.)*

## 1. Frame
- [x] **The dialog:** a header (your picture, "Edit profile", "How you look on every server and in DMs", ×), a two-column body (form, preview), and a pinned footer (hint, Cancel, Save). *(`form_kit::DialogHead`, `.dxf-kit-cols`, `form_kit::SaveBar`. 1060×704, at most 92% of the window. The preview moves under the form below 1000px, the kit's breakpoint, which Agents shares (open question 3 says about 960).)*
- [x] **Unsaved-changes tracking:** Save is disabled when nothing changed, the footer shows "Unsaved changes", and closing with changes asks to discard (README rule 3). Add a test. *(`profile_editor::has_changes` compares the draft with what the editor opened on, the way `save` writes it, so trailing spaces alone are no change. ×, Esc, the backdrop and Cancel all ask through `form_kit::DiscardPrompt`. Tests: `only_a_change_that_save_would_write_counts_as_unsaved`, and the editor's UI test now checks Save starts disabled and Cancel asks first.)*

## 2. Form sections
- [x] **Identity:** *(The note under the name stays today's "This changes your account name across Gromi.", not the mock's "Your name on every server and in DMs.", because it says the account is renamed. `IMAGE_HELP` stays word for word, since the pickers' errors quote it.)*
  - the banner (with Change banner and remove on it), opening the banner crop
  - the picture overlapping the banner (with a camera button), opening the square crop
  - display name, focused on open, with its note
  - "Remove picture"
  - the `IMAGE_HELP` limits under it
- [x] **Status:** a three-option radio group with coloured dots, and the labelled custom status (with the emoji button, README open question 1). *(Native radios inside a fieldset. The emoji button is in: `chat::GlyphPicker` is the usual picker with plain emoji only, because a custom status is text and can't carry a guild's picture. It inserts at the cursor.)*
- [x] **About you:** the bio, with a label. *(With a character count.)*
- [x] **Badges:** shown only when owning a guild or running the server. Two switch rows, each with its icon and a line on where it shows. Each row follows its own condition, as now. *(The mock's labels. Icons match the member list's marks: `CROWN` and `SCREEN`. The section line names whichever reason applies.)*
- [x] **Saved emoji:** *(The help line now always shows, not only when the list is empty. Removing still applies at once, not on Save.)*
  - a count in the heading
  - 48px tiles, each with a remove button on hover or focus
  - a dashed + tile with the "right-click a guild's emoji…" tip
  - the help line
- [x] **Files in direct messages:** folded to two rows with their current values. When open, both pickers with their explanations, Off and Add (README rule 4). *(Either row opens both; "Hide these settings" folds them. The pickers are `connect::BlobServerControls` and `dm_images::FileServerControls`, which the account card's folding fields now wrap, so both places run the same controls.)*

## 3. Preview
- [x] The **"How others see you"** card, fed by the draft and updating as you type. Reuse the real profile card if you can. *(`form_kit::ProfilePreview`, the card Agents uses, fed by the draft. The real `ProfileCard` reads the saved profile from state and can't take a draft. Roles and rank come from `member_list::card_facts`, as on the real card.)*
- [x] The **In [guild] / In DMs** switch (README rule 2 and open question 2), plus the line under the card on what shows where. *(The guild is the open one (`selected_guild`). With none open the switch is hidden and the card shows the DM view.)*

## 4. Finish
- [ ] Go through the Section 0 list: every item is reachable and works (crop, remove, save, both pickers).
- [ ] New strings have ES, PT, ZH and JA.
- [ ] Check it in Burrow and Meadow, at the smallest window size, and with the largest text size.

## Section 0 list (fill in)

Each item: where it is today → where it is after the redesign.

- [ ] **Opening:** the trigger wraps the account row and the profile card's own row (`ProfileEditor { class, children }`, title and aria-label "Edit your profile"); `request` opens it from the workspace menu. Loads the name (`display_name_or`) and the saved fields (`profile_editor::saved_fields`: the server's profile, else this device's copy).
- [ ] **Display name:** shown only when `RenameAccount` is provided; `maxlength` `MAX_USERNAME_LEN`, `truncate_username` on input; note "This changes your account name across Gromi."
- [ ] **Picture:** preview or "none"; "Choose image" → `pick_profile_image` (8 MB, `MAX_AVATAR_INPUT_BYTES`) → `ImageEditor` `CropShape::Square` → `embed_image` (its note goes to the error line); "Remove" when set.
- [ ] **Banner:** preview or "no banner"; "Choose banner" → `pick_profile_image` (`MAX_BANNER_INPUT_BYTES`) → `CropShape::Banner`; "Remove" when set.
- [ ] **A newer pick wins:** `image_generation` makes a stale pick or read do nothing; closing or a crop cancel bumps it (`reset_images`).
- [ ] **Status:** Online, Away, Do not disturb (`profile_editor::STATUSES`) with green, amber and red dots.
- [ ] **Custom status:** placeholder "Custom status (optional)", `maxlength` 80.
- [ ] **Bio:** placeholder "Bio (optional)", `maxlength` 280.
- [ ] **Crown:** "Show a crown on guilds I own" with `OnlyBadge` `GuildOwner`, only when I own a guild (`profile_editor::visibility`).
- [ ] **Server mark:** "Show that I run this server" with `OnlyBadge` `ServerOwner`, only for the operator.
- [ ] **Saved emoji:** heading with the count; the empty-state line "Right-click a guild's emoji in a picker to keep it here. Saved emoji work in DMs."; a tile per emoji titled ":code: — guild", with ✕ (title "Remove from my emoji", aria-label "Remove {0} from my emoji") that removes at once, not on Save; pictures loaded by `use_saved_emoji_pictures`.
- [ ] **Emoji in DMs** (`connect::BlobServerField`, also on the account card): summary "Emoji in DMs — host" or "— off"; the explanation; a select of `blob_server_choices` plus "Off — inside the message"; Remove for a custom server in use; "+ Add" / Cancel; the address field (Enter adds, Escape closes) and its Save; the error note.
- [ ] **Encrypted DM images** (`dm_images::FileServerField`, also on the account card): summary "Encrypted DM images — file server"; the explanation; a select labelled "File server" with Off and the choices; the address field and Add; the error line.
- [ ] **Limits:** `IMAGE_HELP` under the form.
- [ ] **Errors:** one line above the buttons: picker and crop notes, and Save's (a failed rename).
- [ ] **Cancel** and **Save** (both aria-labelled); Save disabled when the name is shown and empty; Save goes through `profile_editor::save` (rename if changed, this device's copy, Nostr, the server) and closes on success, staying open with the error otherwise.
- [ ] **Closing:** clicking the backdrop closes; `data-dxf-steady` on the dialog.

