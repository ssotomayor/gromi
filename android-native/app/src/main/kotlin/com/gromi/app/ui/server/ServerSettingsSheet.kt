package com.gromi.app.ui.server

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gromi.app.i18n.LocalI18n
import com.gromi.app.i18n.t
import com.gromi.app.model.AppsPolicy
import com.gromi.app.model.ServerSettingsForm
import com.gromi.app.model.ServerSettingsSnapshot
import com.gromi.app.model.StorageLevel
import com.gromi.app.model.StorageOverview
import com.gromi.app.nav.BackEntry
import com.gromi.app.nav.BackPriority
import com.gromi.app.theme.Gromi
import com.gromi.app.theme.MonoFamily
import com.gromi.app.ui.components.AppliesAtOnceTag
import com.gromi.app.ui.components.ButtonTone
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.DxTextField
import com.gromi.app.ui.components.FullPage
import com.gromi.app.ui.components.GroupedList
import com.gromi.app.ui.components.GroupedRow
import com.gromi.app.ui.components.PageHeader
import com.gromi.app.ui.components.RadioList
import com.gromi.app.ui.components.RadioOption
import com.gromi.app.ui.components.RowChevron
import com.gromi.app.ui.components.SaveBar
import com.gromi.app.ui.components.SectionLabel
import com.gromi.app.ui.components.SegmentedControl
import com.gromi.app.ui.components.SwitchRow
import com.gromi.app.ui.components.ToneButton
import com.gromi.app.ui.components.TouchTarget
import com.gromi.app.ui.guild.PageNote
import com.gromi.app.ui.guild.SectionPage
import com.gromi.app.ui.guild.SmallAction
import com.gromi.app.ui.guild.mbText
import com.gromi.app.ui.settings.SelectField

/**
 * `ServerSettingsDialog` on a phone: an index of its sections, each its own page, and one Save for
 * every drafted one. A field the launch configuration set is shown and cannot be edited here.
 * Operator of a live session only.
 */
@Composable
fun ServerSettingsSheet(vm: ServerSettingsViewModel) {
    LaunchedEffect(Unit) { vm.attach() }
    BackEntry(BackPriority.SETTINGS, onBack = vm::close)
    val snapshot = vm.snapshot
    var loaded by remember { mutableStateOf(false) }
    LaunchedEffect(snapshot == null) {
        if (snapshot != null) loaded = true else if (loaded) vm.close()
    }
    Box(Modifier.fillMaxSize()) {
        val form = vm.form
        val section = vm.section
        when {
            snapshot == null || form == null -> FullPage { PageHeader(t("Server settings"), vm::close, backIcon = DxIcons.Close, backLabel = t("Close")) }
            section == null -> IndexPage(vm, snapshot, form)
            else -> {
                val toIndex = { vm.showSection(null) }
                // Composed after the sheet's own, so among equals Back leaves the page before the sheet.
                BackEntry(BackPriority.SETTINGS, onBack = toIndex)
                val (title, blurb) = wordsOf(section)
                SectionPage(title, toIndex, subtitle = blurb, bottom = { ServerSaveBar(vm) }) {
                    when (section) {
                        ServerSection.Identity -> IdentityPage(vm, snapshot, form)
                        ServerSection.Guilds -> GuildsPage(vm, snapshot, form)
                        ServerSection.Apps -> AppsPage(vm, snapshot)
                        ServerSection.Storage -> StoragePage(vm, snapshot, form)
                        ServerSection.Uploads -> UploadsPage(vm, form)
                    }
                }
            }
        }
        if (snapshot != null) StoragePrompts(vm, snapshot)
    }
}

@Composable
private fun wordsOf(section: ServerSection): Pair<String, String> = when (section) {
    ServerSection.Identity -> t("Identity") to t("How people find this server, and what they see before joining.")
    ServerSection.Guilds -> t("Guilds") to t("Who can create guilds here, and where new people arrive.")
    ServerSection.Apps -> t("Apps") to t("Which apps guilds can install on this server.")
    ServerSection.Storage -> t("Storage") to t("What this server keeps on disk, and what happens when it fills up.")
    ServerSection.Uploads -> t("Upload sizes") to t("The largest single upload, the same in every guild.")
}

private fun iconOf(section: ServerSection): ImageVector = when (section) {
    ServerSection.Identity -> DxIcons.Server
    ServerSection.Guilds -> DxIcons.Users
    ServerSection.Apps -> DxIcons.Apps
    ServerSection.Storage -> DxIcons.Folder
    ServerSection.Uploads -> DxIcons.Upload
}

/** The way in: a row per section saying where it stands. */
@Composable
private fun IndexPage(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot, form: ServerSettingsForm) {
    val colors = Gromi.colors
    val unsaved = unsavedSections(snapshot.form, form)
    val dotLabel = t("Unsaved changes here")
    FullPage {
        PageHeader(t("Server settings"), vm::close, subtitle = t("Server owner only"), backIcon = DxIcons.Close, backLabel = t("Close"))
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            snapshot.storage?.let { FullBanner(it) }
            GroupedList(dividerInset = 49.dp) {
                for (section in ServerSection.entries) {
                    key(section) {
                        GroupedRow(
                            title = wordsOf(section).first,
                            icon = iconOf(section),
                            subtitle = summaryOf(section, snapshot, form),
                            minHeight = 60.dp,
                            onClick = { vm.showSection(section) },
                        ) {
                            if (section in unsaved) {
                                Box(Modifier.size(8.dp).clip(CircleShape).background(colors.warn).semantics { contentDescription = dotLabel })
                            }
                            RowChevron()
                        }
                    }
                }
            }
        }
        ServerSaveBar(vm)
    }
}

/** A section's row on the index: what the form holds now, in a line. */
@Composable
private fun summaryOf(section: ServerSection, snapshot: ServerSettingsSnapshot, form: ServerSettingsForm): String = when (section) {
    ServerSection.Identity -> form.name.ifBlank { t("No name set") }
    ServerSection.Guilds -> if (form.operatorsOnly) t("Only the server owner") else t("Anyone on this server")
    ServerSection.Apps -> when (snapshot.apps?.policy) {
        AppsPolicy.Open -> t("Any app")
        AppsPolicy.Approved -> t("Only approved")
        AppsPolicy.Off -> t("No apps")
        null -> t("Loading…")
    }
    ServerSection.Storage -> snapshot.storage?.let { t("{0} of {1} used", it.used, it.limit) } ?: t("Loading…")
    ServerSection.Uploads -> form.uploadKb.toLongOrNull()?.let { t("Chat {0} MB", mbText(it)) }.orEmpty()
}

@Composable
private fun ServerSaveBar(vm: ServerSettingsViewModel) {
    val colors = Gromi.colors
    Column(Modifier.fillMaxWidth()) {
        vm.error?.let {
            Text(
                LocalI18n.current.message(it),
                color = colors.danger,
                fontSize = 12.sp,
                lineHeight = 17.sp,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp).semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        SaveBar(vm.changes.dirty, onDiscard = vm::discard, onSave = vm::save)
    }
}

/** A label over its group, with the note under it. */
@Composable
internal fun Group(label: String, note: String? = null, atOnce: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionLabel(label)
            if (atOnce) AppliesAtOnceTag()
        }
        content()
        if (!note.isNullOrEmpty()) PageNote(note)
    }
}

/** A text the launch configuration may pin: drawn, not editable. */
@Composable
private fun Input(value: String, onType: (String) -> Unit, enabled: Boolean = true, placeholder: String? = null, modifier: Modifier = Modifier) {
    Box(modifier.alpha(if (enabled) 1f else 0.6f)) {
        DxTextField(value, { if (enabled) onType(it) }, placeholder = placeholder)
    }
}

/** A setting that is one number: its name, then the value and unit in a box. */
@Composable
internal fun NumberRow(
    icon: ImageVector,
    title: String,
    value: String,
    unit: String,
    subtitle: String? = null,
    decimal: Boolean = false,
    enabled: Boolean = true,
    onChange: (String) -> Unit,
) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(10.dp)
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    GroupedRow(title = title, icon = icon, subtitle = subtitle, minHeight = 60.dp) {
        // The box is the field itself, so all 48 dp of it take the tap.
        BasicTextField(
            value = if (value == UNSET) "" else value,
            onValueChange = { typed -> onChange(numberTyped(typed, decimal)) },
            enabled = enabled,
            modifier = Modifier
                .widthIn(min = 96.dp, max = 132.dp)
                .heightIn(min = TouchTarget)
                .alpha(if (enabled) 1f else 0.6f)
                .clip(shape)
                .background(colors.panel2)
                .border(1.dp, if (focused) colors.accent else colors.borderStrong, shape)
                .padding(horizontal = 10.dp)
                .semantics { contentDescription = title },
            textStyle = TextStyle(color = colors.text, fontFamily = MonoFamily, fontSize = 14.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.End),
            cursorBrush = SolidColor(colors.accent),
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = if (decimal) KeyboardType.Decimal else KeyboardType.Number),
            interactionSource = interaction,
            decorationBox = { field ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.End)) {
                    Box(Modifier.weight(1f, fill = false).widthIn(min = 48.dp), contentAlignment = Alignment.CenterEnd) { field() }
                    Text(unit, color = colors.textDim, fontFamily = MonoFamily, fontSize = 11.sp)
                }
            },
        )
    }
}

/** No limit, or a number of [unit]: a blank [value] is no limit, as the form keeps it. */
@Composable
private fun LimitedRows(
    icon: ImageVector,
    title: String,
    value: String,
    off: String,
    on: String,
    start: String,
    unit: String,
    onChange: (String) -> Unit,
) {
    val limited = value.isNotEmpty()
    Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, color = Gromi.colors.text, fontSize = 14.5.sp)
        SegmentedControl(
            listOf(false to off, true to on),
            limited,
            { pick -> if (pick != limited) onChange(if (pick) start else "") },
            Modifier.fillMaxWidth(),
            fill = true,
        )
    }
    if (limited) NumberRow(icon, on, value, unit, onChange = onChange)
}

@Composable
private fun IdentityPage(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot, form: ServerSettingsForm) {
    val pinned = snapshot.pinned
    if (!snapshot.publishes) PageNote(t("This server is not published on a Signpost, so the name only labels it in members' server list."))
    Group(
        t("Server name"),
        if (pinned.name) snapshot.pinHint else t("What friends type to find it, and what the server list calls it. Blank asks the Signpost for a random code."),
    ) {
        Input(form.name, { typed -> vm.edit { it.copy(name = typed) } }, enabled = !pinned.name)
    }
    Group(t("Description"), if (pinned.description) snapshot.pinHint else t("One line shown beside the name.")) {
        Input(
            form.description,
            { typed -> vm.edit { it.copy(description = typed) } },
            enabled = !pinned.description,
            placeholder = t("What is this server about?"),
        )
    }
    Group(t("Being found"), snapshot.pinHint.takeIf { pinned.listedPublic }) {
        GroupedList {
            SwitchRow(
                t("List it in the public directory"),
                form.listedPublic,
                { on -> vm.edit { it.copy(listedPublic = on) } },
                icon = DxIcons.Globe,
                subtitle = t("Otherwise only someone who knows the name or code finds it."),
                enabled = !pinned.listedPublic,
            )
        }
    }
    Group(
        t("Location on the globe"),
        if (pinned.location) snapshot.pinHint else t("You choose it, and it is rounded to a tenth of a degree. Leave both blank to stay off the globe."),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Input(form.lat, { typed -> vm.edit { it.copy(lat = typed) } }, enabled = !pinned.location, placeholder = t("Latitude"), modifier = Modifier.weight(1f))
            Input(form.lon, { typed -> vm.edit { it.copy(lon = typed) } }, enabled = !pinned.location, placeholder = t("Longitude"), modifier = Modifier.weight(1f))
        }
    }
}

@Composable
private fun GuildsPage(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot, form: ServerSettingsForm) {
    val guilds = t("guilds")
    Group(t("Who can create guilds"), t("Guilds that already exist stay.")) {
        RadioList(
            listOf(
                RadioOption(false, t("Anyone on this server"), t("Every member can start a guild of their own.")),
                RadioOption(true, t("Only the server owner"), t("Nobody else can create one.")),
            ),
            form.operatorsOnly,
            { on -> vm.edit { it.copy(operatorsOnly = on) } },
        )
    }
    Group(t("How many"), t("Counts every guild, the Lobby too.") + " " + t("Lowering these never removes a guild.")) {
        GroupedList {
            NumberRow(DxIcons.User, t("Guilds one person can own"), form.maxGuilds, guilds) { typed -> vm.edit { it.copy(maxGuilds = typed) } }
            LimitedRows(DxIcons.Users, t("Guilds on this server"), form.maxTotalGuilds, t("No limit"), t("Up to"), "100", guilds) { typed ->
                vm.edit { it.copy(maxTotalGuilds = typed) }
            }
        }
    }
    Group(t("Where newcomers land"), t("Public guilds you belong to."), atOnce = true) {
        val system = t("The system guilds")
        val options = buildList<Pair<String?, String>> {
            add(null to system)
            snapshot.defaultChoices.forEach { add(it.guildId to it.name) }
            val unlisted = snapshot.unlistedDefault
            val current = snapshot.defaultGuild
            if (unlisted != null && current != null) add(current to unlisted)
        }
        SelectField(
            description = t("Where newcomers land"),
            current = options.firstOrNull { it.first == snapshot.defaultGuild }?.second ?: system,
            options = options,
            onPick = vm::setDefaultGuild,
        )
        if (snapshot.privateDefault) {
            PageNote(
                t("This guild is private, so newcomers join no guild. They can still browse public guilds, or create one if this server lets them."),
                color = Gromi.colors.warn,
            )
        }
    }
}

/** Refusals have begun: said on the index and over Storage. */
@Composable
private fun FullBanner(storage: StorageOverview) {
    if (storage.level != StorageLevel.Full) return
    val colors = Gromi.colors
    val shape = RoundedCornerShape(14.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).border(1.dp, colors.danger, shape).padding(14.dp).semantics { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(t("Storage is full."), color = colors.danger, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
        Text(
            t("New chat pictures and files are being refused. Free up space or raise the limit."),
            color = colors.text,
            fontSize = 13.sp,
            lineHeight = 18.sp,
        )
    }
}

@Composable
private fun StoragePage(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot, form: ServerSettingsForm) {
    val storage = snapshot.storage
    val days = t("days")
    if (storage != null) {
        FullBanner(storage)
        SpaceUsed(storage)
        ToneButton(
            t("Free up space"),
            vm::askFreeSpace,
            Modifier.fillMaxWidth(),
            tone = if (storage.level == StorageLevel.Full) ButtonTone.Danger else ButtonTone.Soft,
            icon = DxIcons.Trash,
        )
        snapshot.cleanup?.takeIf { it.done }?.let { PageNote(t("{0} freed.", it.both.freed)) }
    }
    val pinned = snapshot.pinned.mediaMaxBytes
    Group(t("Storage limit"), if (pinned) snapshot.pinHint else null) {
        GroupedList {
            NumberRow(DxIcons.Folder, t("Storage limit"), form.mediaMb, "MB", subtitle = t("The most this server keeps on disk."), enabled = !pinned) { typed ->
                vm.edit { it.copy(mediaMb = typed) }
            }
        }
    }
    Group(t("When storage is full"), t("Avatars, emojis and sounds keep working, and pinned messages are never touched.")) {
        RadioList(
            listOf(
                RadioOption(false, t("Refuse new pictures and files"), t("Until you free up space or raise the limit. Nothing is deleted.")),
                RadioOption(true, t("Delete the oldest to make room"), t("The oldest chat pictures and files go first. Their messages stay.")),
            ),
            form.deleteOldest,
            { on -> vm.edit { it.copy(deleteOldest = on) } },
        )
    }
    Group(t("How long things are kept"), t("Applies to every guild, including what is already stored.")) {
        GroupedList {
            LimitedRows(DxIcons.Image, t("Chat pictures"), form.imageDays, t("Forever"), t("Delete after"), "365", days) { typed ->
                vm.edit { it.copy(imageDays = typed) }
            }
            NumberRow(DxIcons.Paperclip, t("Chat files"), form.fileDays, days) { typed -> vm.edit { it.copy(fileDays = typed) } }
            LimitedRows(DxIcons.Chat, t("Messages"), form.messageDays, t("Forever"), t("Delete after"), "365", days) { typed ->
                vm.edit { it.copy(messageDays = typed) }
            }
        }
    }
}

@Composable
private fun partColors(): List<Color> {
    val colors = Gromi.colors
    return listOf(colors.accent, colors.violet, colors.amber, colors.success, colors.textDim, colors.borderStrong)
}

/** How much is used, a bar of what by, and its legend. */
@Composable
private fun SpaceUsed(storage: StorageOverview) {
    val colors = Gromi.colors
    val parts = storage.parts.zip(partColors())
    Group(t("Space used")) {
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(storage.used, color = if (storage.level == StorageLevel.Full) colors.danger else colors.text, fontSize = 28.sp, fontWeight = FontWeight.SemiBold)
            Text(t("of {0} used", storage.limit), color = colors.textMuted, fontSize = 13.sp, modifier = Modifier.padding(bottom = 5.dp))
        }
        Row(
            Modifier.fillMaxWidth().height(12.dp).clip(RoundedCornerShape(6.dp)).background(colors.panel2).clearAndSetSemantics {},
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            var left = 1f
            for ((part, color) in parts) {
                if (part.share <= 0f || left <= 0f) continue
                Box(Modifier.fillMaxWidth((part.share / left).coerceIn(0f, 1f)).fillMaxHeight().background(color))
                left -= part.share
            }
        }
        GroupedList {
            for ((part, color) in parts) {
                GroupedRow(title = part.label, minHeight = 44.dp) {
                    Text(part.size, color = colors.textMuted, fontFamily = MonoFamily, fontSize = 13.sp)
                    Box(Modifier.size(9.dp).clip(RoundedCornerShape(3.dp)).background(color))
                }
            }
        }
    }
}

@Composable
private fun UploadsPage(vm: ServerSettingsViewModel, form: ServerSettingsForm) {
    Group(t("Largest upload"), t("Up to 10 MB each. Changes apply to new uploads.")) {
        GroupedList {
            SizeRow(DxIcons.Image, t("Chat pictures and files"), null, form.uploadKb) { kb -> vm.edit { it.copy(uploadKb = kb) } }
            SizeRow(DxIcons.User, t("Guild icons, banners and event covers"), t("Personal avatars and banners are always limited to 2 MB."), form.avatarKb) { kb ->
                vm.edit { it.copy(avatarKb = kb) }
            }
            SizeRow(DxIcons.Sticker, t("Stickers"), t("Emojis are always limited to 256 KB."), form.stickerKb) { kb -> vm.edit { it.copy(stickerKb = kb) } }
        }
    }
}

/** Typed in MB, kept in KB: the text stays as typed until the KB it stands for changes elsewhere. */
@Composable
private fun SizeRow(icon: ImageVector, title: String, subtitle: String?, kb: String, onKb: (String) -> Unit) {
    var typed by remember { mutableStateOf(mbTyped(kb)) }
    LaunchedEffect(kb) { if (kbOf(typed) != kb) typed = mbTyped(kb) }
    NumberRow(icon, title, typed, "MB", subtitle = subtitle, decimal = true) { next ->
        typed = next
        onKb(kbOf(next))
    }
}

/** Who may install apps, the operator's lists, and every guild's installs. */
@Composable
private fun AppsPage(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot) {
    val colors = Gromi.colors
    val apps = snapshot.apps
    if (apps == null) {
        PageNote(t("Loading…"))
        return
    }
    Group(
        t("Who can install apps"),
        t("Your own installs and the agents you offer are never blocked. Changing this removes nothing already installed."),
        atOnce = true,
    ) {
        RadioList(
            listOf(
                RadioOption(AppsPolicy.Open, t("Any app"), t("Guild admins choose.")),
                RadioOption(AppsPolicy.Approved, t("Only approved"), t("Apps you list below.")),
                RadioOption(AppsPolicy.Off, t("No apps"), t("Nobody but you.")),
            ),
            apps.policy,
            vm::choosePolicy,
        )
    }
    Group(t("Installed on this server"), t("A ban removes the app from every guild on this server and stops it being installed again.")) {
        if (apps.installs.isEmpty()) {
            PageNote(t("No guild has installed an app."))
        } else {
            GroupedList {
                for (install in apps.installs) {
                    val name = if (install.agent) install.name + " · " + t("AI") else install.name
                    GroupedRow(title = name, icon = DxIcons.Bot, subtitle = t("In {0}", install.guildName), minHeight = 60.dp) {
                        SmallAction(t("Ban"), colors.danger, bordered = true) { vm.ban(install.botPubkey, true) }
                    }
                }
            }
        }
    }
    Group(t("Approved apps")) {
        for (key in apps.approved) KeyRow(key, t("Remove")) { vm.approve(key, false) }
        KeyInput(vm.approveInput, vm::typeApprove, t("Approve"), colors.accent) { vm.approve(vm.approveInput, true) }
    }
    Group(t("Banned apps")) {
        for (key in apps.banned) KeyRow(key, t("Lift ban")) { vm.ban(key, false) }
        KeyInput(vm.banInput, vm::typeBan, t("Ban"), colors.danger) { vm.ban(vm.banInput, true) }
    }
}

@Composable
private fun KeyRow(key: String, action: String, onClick: () -> Unit) {
    val colors = Gromi.colors
    Row(Modifier.fillMaxWidth().heightIn(min = TouchTarget), verticalAlignment = Alignment.CenterVertically) {
        Text(key, color = colors.text, fontSize = 11.sp, fontFamily = MonoFamily, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        SmallAction(action, colors.textDim, bordered = false, onClick = onClick)
    }
}

@Composable
private fun KeyInput(value: String, onType: (String) -> Unit, action: String, color: Color, onSubmit: () -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        DxTextField(value, onType, Modifier.weight(1f), placeholder = t("App key (npub or hex)"), fontFamily = MonoFamily, fontSize = 12f)
        SmallAction(action, color, bordered = true, onClick = onSubmit)
    }
}
