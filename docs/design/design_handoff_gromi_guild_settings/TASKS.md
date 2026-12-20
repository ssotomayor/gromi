# Tasks: Guild settings and Create channel redesign

Work top to bottom. Paths are from `client/src/`. Commit after each task.

## 0. Groundwork
- [x] Read `README.md`, open `Guild Settings.dc.html`, and read its notes and captions.
- [x] List every control, message and confirm in the seven tabs (`features/guild_settings.rs`, `features/guild_leveling.rs`, `features/roles.rs`, `role_admin.rs`, the settings part of `features/soundboard.rs`) at the bottom of this file. Mark each **Save** or **at once**. It's the checklist for README rule 1.
- [x] Check whether the Agents / Edit profile redesign components exist (dialog frame, card, switch, chip, button). Reuse them, or build them shared.
  - *Note:* they exist in `features/form_kit.rs` + `assets/form_kit.css` (`DialogHead`, `Section`, `Switch`, `SaveBar`, `DiscardPrompt`, `icon`). Reused here; the chip, choice cards, stepper, meter and floating bar this dialog adds go into the same kit, so Agents and Edit profile can take them later.

## 1. Frame and save model
- [x] **The dialog:** a header (guild icon, "Guild settings", guild name, ×), and a grouped menu with counts and the unsaved dot (README rule 2).
- [x] **Tab header:** a title, a description, an optional "Applies at once" chip, and an optional right-side meter.
- [x] **The floating unsaved bar** and the discard-on-close confirm (README rule 3). Remove the old permanent footer. Add a test that at-once actions never make the draft dirty.
  - *Note:* picking a member-list order used to mark Leveling unsaved until the server's echo arrived, because the draft's `member_sort` follows the pick. `changes` now compares Leveling without it (Save still sends the draft's). Test: `what_applies_at_once_never_counts_as_unsaved`.
  - *Note:* after Save the bar says "Saving…" until the echo makes the form clean, then "Saved." for 2 s; with no echo in 8 s it goes back to the unsaved state.
  - *Note:* the tab blurbs for Roles, Emoji and Soundboard are shorter on desktop (`GuildTab::blurb`), because the chip says "Applies at once". Android still reads `heading()`, unchanged.
  - *Note:* the catalogue translates "guild" as "comunidad / comunidade / 社区 / コミュニティ", so the existing, otherwise unused "Community" entry was retranslated ("Convivencia", "Convivência", "社群互动", "交流") to keep the two menu headings apart.

## 2. Tabs
- [x] **Overview:** the name and description card, the banner with the overlapping icon and its buttons, and the live preview column.
  - *Note:* the preview is a simplified copy (open question 2): the real channel-list header and guild card read the saved guild, not a draft.
  - *Note:* the picture inputs are focusable now (visually hidden, inside their label), so keyboard users can reach Change icon / Change banner.
- [x] **Access:**
  - visibility and join-mode choice cards
  - the large invite code with Copy and New code
  - the "rules needed" warning with Write rules (opens `RulesEditor`)
  - the Lockdown switch row
  - *Note:* the join cards keep today's descriptions (README rule 1); the Public/Private help is the mock's, and replaces "Private guilds are hidden from the browse directory…". Lockdown uses the mock's wording.
- [x] **Roles:** member order, the draggable role list with counts and selection, the grouped permission switches with Owner only badges, Save, Delete and Create role.
  - *Note:* the first role opens in the editor; with none, a "Pick a role" placeholder. Delete role still asks nothing, as today. The colour is the native picker drawn as a swatch: preset swatches would need hex values in code.
- [x] **Moderation:**
  - the retention stepper and switch, with the server cap text
  - kick or ban by key
  - bans
  - the audit table (README rule 4): action labels in the catalogue, name resolution, relative time, filter
  - *Note:* with a server cap, `Draft::of` already holds the cap, so "Keep as long as the server allows" sets the cap (blank without one); off starts the stepper at 7.
  - *Note:* the server sends the newest 100 entries and `FetchAuditLog` has no paging, so Load more shows the next 50 of those.
  - *Note:* `set_join_gate` and `auto_panic` entries also get labels; an unknown action shows its code.
- [x] **Leveling:**
  - the master switch
  - Earned by steppers
  - Earned in, with Every channel / Only these and chips
  - Ranks, with the meter, colour bar and compact rows
  - the announcement, with token buttons and live preview
  - *Note:* the preview runs the protocol's own `level_up_text` on the sanitised draft, for you reaching the first rank (level 2 without ranks). Token buttons add the token at the end of the message.
- [x] **Emoji:** the meter, the drop zone (several images, each named before Add), search, and the tile grid with hover and focus actions.
  - *Note:* rename is the pencil, then Enter or ✓ saves and Esc or ✕ cancels. Remove still asks nothing, as today.
- [x] **Soundboard:** the meter, the full banner, search, the tile grid with play/stop and ⋮ menu, and today's Add sounds flow reached from "Add sounds".

  - *Note:* the tile plays but cannot stop: a preview goes to the native output fire-and-forget, with no handle. No length is shown: `GuildSound` carries none, and decoding every sound to measure it would cost more than the line is worth.
## 3. Create channel
- [x] Build the Create channel dialog (README frame 8 and rule 10), opened from the guild menu.
  - *Note:* it is mounted by `MenuHost` at the workspace root (trap 22). It waits for the answer: the new channel closes it (a text channel is opened, a voice channel or divider is lit in the list for 2.4 s), and a refusal, which arrives as the error toast, is taken into the dialog instead. Nothing back in 10 s says so.
  - *Note:* the voice limit is now "No limit / Up to" with a stepper from 1 to 99; the old field took any number up to 65535. A limit above 99 can still be set from the channel's menu.
  - *Note:* a text channel's topic now goes in `CreateChannel` (`channel_admin::create` takes it; Android passes none, as before).
- [x] Remove the inline `CreateChannelForm` and its `create_for` state from the channel list. Keep the strings that are still used.
- [x] Test: each kind sends the right `CreateChannel` fields (No limit = 0, topic only for text). `channel_admin::each_kind_sends_only_its_own_fields`.

## 4. Finish
- [ ] Go through the Section 0 list: every item is reachable and works, and every "at once" item is marked as such in the UI.
- [ ] New strings have ES, PT, ZH and JA.
- [ ] Check it in Burrow and Meadow, at the smallest window size, with the largest text size, and with keyboard only.

## Section 0 list (fill in)

Where each control lives today, and how it applies. **Save** = held in the draft and sent by Save changes (`guild_settings_form::Changes::messages`). **at once** = sent the moment it is used.

### Frame
- [ ] Title "Guild settings — {name}", ✕ close · *at once*
- [ ] Tabs filtered by permission (`form::tabs`); Manage roles alone opens on Roles · —
- [ ] Gold dot "Unsaved changes here" on a tab with unsaved edits (`changes.unsaved`) · —
- [ ] Footer: "Unsaved changes." / "Saved." · Discard/Close · Save changes (disabled while clean or name empty) · *Save*
- [ ] Icon/banner echo adoption after save (`awaiting_echo`) · —

### Overview — all **Save**
- [ ] Guild name (max 64), "A guild needs a name." when blank; Save disabled then
- [ ] Description (max 280), placeholder "Describe this guild…"
- [ ] Icon preview / "none"; Banner preview / "no banner" ("Banner — shown above the channel list")
- [ ] "Icon…" pick with square crop (`ImagePickButton`), "Clear icon"
- [ ] "Banner…" pick with banner crop, "Clear banner"
- [ ] Image help: "Icon: square works best. Banner: wide (about 4:1). " + `IMAGE_HELP`
- [ ] Pick note (size/format refusals, "Couldn't read that file.")

### Access
- [ ] Private (invite-only) + "Private guilds are hidden from the browse directory; people join with the invite code below." · *Save*
- [ ] Invite code shown ("…" until it arrives) · —
- [ ] Copy → "Copied!" · *at once*
- [ ] Rotate ("Invalidate the current code and mint a new one"), "Rotating takes effect at once — it is not held for the Save button." · *at once*
- [ ] Join gate: join freely / accept rules / solve a challenge / accept rules and solve a challenge, each with its description line · *Save*
- [ ] Rules preview (markdown) or "No rules written yet.", "Edit rules" · *Save*
- [ ] `RulesEditor`: Write / Preview / Done, placeholder "Rules new members must accept…", markdown help "… Saved with Save.", `n/MAX_RULES_CHARS` · *Save*
- [ ] "🚨 Lockdown — reject all new joins" (`panic_mode`) · *Save*

### Moderation
- [ ] Message retention: days field (1…cap or 3650), placeholder cap or "forever" · *Save*
- [ ] Retention help, with the server cap text when the server sets one, else "Blank keeps everything forever." · —
- [ ] Kick or ban by key (`ByKeyModeration`): "npub1… or hex key", Kick (if kick), Ban (if ban), key errors · *at once after confirm*
- [ ] Kick confirm "Kick {0}? They lose their roles, level and rank here. They can rejoin later, starting over." / Ban confirm "Ban {0}? … can't rejoin, even by invite." with Kick/Ban and Cancel · *at once*
- [ ] Bans (ban permission only): "Nobody is banned.", rows name + short key (full key tooltip), Unban, scroll-to-load and "Load more" · *at once*
- [ ] Audit log: "No moderation actions yet.", actor name (key tooltip), action label, target, detail; newest 50 of the 100 the server sends · —

### Leveling — all **Save** (`draft: Signal<Leveling>`)
- [ ] "Members earn experience here" (`enabled`); everything below hidden when off
- [ ] Earned by: Sending a message / Adding a reaction / Each minute in voice (0…`MAX_XP_PER_ACTION` xp)
- [ ] Cooldown between awards (0…`MAX_XP_COOLDOWN` seconds), "Zero pays out every time. Voice ignores this — a minute is already the gap."
- [ ] Earned in: channel ticks; "No channels yet."; "Nothing ticked means every channel earns." / "Only the ticked channels earn."; "Hidden channels never earn." when one exists
- [ ] Rank names `n/MAX_TIERS`: "No names yet — members show as Lv1, Lv2 and so on."; rows xp, name (max `MAX_TIER_NAME`), emoji ("Emoji shown beside this rank's members"), colour, Remove; "+ Rank" (hidden when full)
- [ ] Rank help: "A member wears the highest rank they have reached. Rows are sorted by threshold when you save, and one without a name is dropped."
- [ ] Level-up announcement: Don't announce / Where it was earned / a text channel; message (placeholder `DEFAULT_LEVEL_UP_MESSAGE`, max `MAX_LEVEL_UP_MESSAGE`)
- [ ] Announcement help: the four tokens line; "A minute in voice posts in the first text channel." (Earned); "With ranks, a post goes out only when someone reaches a new rank, and the level is that rank's number." (ranks)

### Roles — all **at once**
- [ ] Member list order (Manage guild): By name / By level — most experienced first / By role — in the order below / By rank — highest first; read-only label without Manage guild · *at once* (draft follows so Save doesn't send the old order)
- [ ] Order help "Applies at once. Whoever is online or in voice still comes first; …"
- [ ] "Defined roles"; "Drag to reorder. The top role is listed first when members are ordered by role." (2+ roles); pointer drag reorder (`role_admin::reorder`)
- [ ] Empty: "No roles yet. Create one below, then assign it from the member list (right-click a member)."
- [ ] Role rows: colour dot, name, permission chips, Delete (no confirm today), click to edit
- [ ] Editor: "Edit role"/"New role", "+ new instead", name (max 32, "Role name (e.g. Moderator)"), colour
- [ ] "Permissions", base line "Everyone can already read, post, react, upload, send stickers and join voice. A role adds the powers below."
- [ ] One checkbox per `on_roles` permission with label and description; "Only the owner can grant" on Manage roles / Manage guild, locked for non-owners
- [ ] Save role / Create role (blank name sends nothing)

### Emoji — all **at once**
- [ ] "Custom emoji" `n/MAX_EMOJIS_PER_GUILD`; help "Members of this guild type :name: to use them. PNG, JPEG, GIF or WebP, up to 256 KB."
- [ ] Add: image pick ("Choose an image", 256 KB check), name (max `MAX_SHORTCODE_LEN`), Add (disabled without both); shortcode check `BAD_SHORTCODE`, `NO_PICTURE`, `EMOJI_TOO_LARGE`, "Couldn't read that file."
- [ ] Full: "This guild has reached the emoji limit. Remove one to add another."
- [ ] Empty: "No custom emoji yet."
- [ ] Rows: image, `:code:`, provenance (adder key tooltip), Rename → field + Save, Remove (no confirm)

### Soundboard — all **at once**
- [ ] "Soundboard" `n/MAX_SOUNDS_PER_GUILD`; help "Anyone in a voice channel here can play these … MP3, OGG or WAV, up to {0} KB and {1} seconds each. Stored on this server."
- [ ] Choose files (multiple, "Choose one or more MP3, OGG or WAV files"), "Checking {0}…", skipped-files error "Skipped …"
- [ ] "Pick several at once; each gets a name and a preview before it is added." / "{0} ready to add"
- [ ] Pending rows: preview ("Preview — only you hear it"), emoji, name (red when invalid), "{0} s", ✕ "Don't add this one"; "Add 1 sound"/"Add {0} sounds"/"Adding…", Clear
- [ ] Full: "This guild has reached the sound limit. Remove one to add another."
- [ ] Empty: "No sounds yet."
- [ ] Rows: preview (disabled "Loading…" until fetched), emoji button ("Choose an emoji for this sound", clearable), name, provenance, Rename → field + Save, Remove (no confirm)

### Create channel (channel list, `CreateChannelForm`) — **at once**
- [ ] Opened by guild menu "Create channel" (switches to the guild first)
- [ ] Name ("Channel name…" / "Divider text or emoji…", max 64), kinds "# Text" / "♪ Voice" / "— Divider", Add
- [ ] Voice: limit input (`VoiceLimitInput`, 0 = none); Divider: "Title ——" / "—— Line ——"
- [ ] Blank name sends nothing; submit closes the form
