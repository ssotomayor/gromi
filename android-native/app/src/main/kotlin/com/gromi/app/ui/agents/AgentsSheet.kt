package com.gromi.app.ui.agents

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gromi.app.i18n.LocalI18n
import com.gromi.app.i18n.t
import com.gromi.app.model.AgentEditor
import com.gromi.app.model.AgentForm
import com.gromi.app.model.AgentLight
import com.gromi.app.model.AgentPlace
import com.gromi.app.model.AgentRow
import com.gromi.app.model.ServerAgentEditor
import com.gromi.app.model.ServerAgentRow
import com.gromi.app.nav.BackEntry
import com.gromi.app.nav.BackPriority
import com.gromi.app.theme.DisplayFamily
import com.gromi.app.theme.Gromi
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.FullSheet
import com.gromi.app.ui.components.PrimaryButton
import com.gromi.app.ui.components.TouchTarget
import com.gromi.app.ui.guild.Hint
import com.gromi.app.ui.guild.SectionLabel
import com.gromi.app.ui.guild.SmallAction
import com.gromi.app.ui.profile.CropEditorFor

/**
 * `AgentsDialog` on a phone: the list, or one agent's page or form in its place (back returns to
 * the list). Mounted over Home and a server alike; the server half is the operator's.
 */
@Composable
fun AgentsSheet(vm: AgentsViewModel) {
    LaunchedEffect(Unit) { vm.attach() }
    BackEntry(BackPriority.SETTINGS, onBack = vm::close)
    BackEntry(BackPriority.SETTINGS, enabled = vm.pick != null) { if (vm.editing) vm.cancelEditing() else vm.choose(null) }
    BackEntry(BackPriority.SETTINGS, enabled = vm.crop != null, onBack = vm::closeCrop)
    Box(Modifier.fillMaxSize()) {
        FullSheet(t("Agents"), vm::close) {
            val pick = vm.pick
            val form = vm.form
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when {
                    pick == null -> AgentList(vm)
                    form == null -> Unit
                    pick is AgentPick.Mine -> vm.editor?.let { editor -> key(pick) { MineDetail(vm, pick, editor, form) } }
                    pick is AgentPick.OnServer -> vm.serverEditor?.let { editor -> key(pick) { ServerDetail(vm, pick, editor, form) } }
                }
            }
        }
        vm.crop?.let { (path, shape) ->
            key(path) {
                CropEditorFor(
                    vm.core,
                    path,
                    shape,
                    crop = { rect -> vm.core.profilePicture(path, shape, rect) },
                    onCancel = vm::closeCrop,
                    onApply = { value: String -> vm.cropped(shape, value) },
                )
            }
        }
    }
}

/** The left column on the desktop: two groups, then one New agent that asks where it runs. */
@Composable
private fun AgentList(vm: AgentsViewModel) {
    val colors = Gromi.colors
    val panel = vm.panel
    var asking by rememberSaveable { mutableStateOf(false) }
    val startMine = { vm.choose(AgentPick.Mine(null)) }
    val startServer = { vm.choose(AgentPick.OnServer(null)) }
    Column(Modifier.fillMaxSize()) {
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(t("AI members that answer when they're mentioned"), color = colors.textMuted, fontSize = 12.sp)
            if (panel.mine.isEmpty() && panel.server.isEmpty()) {
                EmptyState(panel.operator, startMine, startServer)
            } else {
                GroupHead(DxIcons.Smartphone, t("On this device"), operator = false)
                if (panel.mine.isEmpty()) Hint(t("Runs while Gromi is open."))
                for (agent in panel.mine) {
                    ListRow(agent.name, mineLine(vm, agent), statusLabel(agent.light, agent.enabled), agent.gnome, if (agent.enabled) agent.light else AgentLight.Off) {
                        vm.choose(AgentPick.Mine(agent.pubkey))
                    }
                }
                if (panel.operator) {
                    GroupHead(DxIcons.Server, t("On this server"), operator = true)
                    if (panel.server.isEmpty()) Hint(t("Stays online when your app is closed."))
                    for (agent in panel.server) {
                        ListRow(agent.name, serverLine(agent), statusLabel(serverLight(agent.online), enabled = true), agent.gnome, serverLight(agent.online)) {
                            vm.choose(AgentPick.OnServer(agent.pubkey))
                        }
                    }
                }
            }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(colors.border))
        Column(Modifier.fillMaxWidth().padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (asking && panel.operator) {
                PlaceChoice(DxIcons.Smartphone, t("On this device"), t("Uses your API key, which never leaves this device. Runs while Gromi is open.")) {
                    asking = false
                    startMine()
                }
                PlaceChoice(DxIcons.Server, t("On this server"), t("Stays online when your app is closed. The server keeps the key.")) {
                    asking = false
                    startServer()
                }
            }
            PrimaryButton(t("New agent"), onClick = { if (panel.operator) asking = !asking else startMine() }, icon = DxIcons.Plus)
        }
    }
}

@Composable
private fun GroupHead(icon: ImageVector, title: String, operator: Boolean) {
    val colors = Gromi.colors
    Row(Modifier.padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Icon(icon, null, tint = colors.textDim, modifier = Modifier.size(13.dp))
        SectionLabel(title)
        if (operator) Badge(t("Operator"), colors.warn)
    }
}

@Composable
private fun PlaceChoice(icon: ImageVector, title: String, line: String, onClick: () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(10.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = TouchTarget)
            .clip(shape)
            .border(1.dp, colors.border, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(icon, null, tint = colors.accent, modifier = Modifier.size(18.dp))
        Column(Modifier.weight(1f)) {
            Text(title, color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text(line, color = colors.textDim, fontSize = 11.sp)
        }
    }
}

@Composable
private fun ListRow(name: String, line: String, status: String, gnome: String, light: AgentLight, onClick: () -> Unit) {
    val colors = Gromi.colors
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clip(RoundedCornerShape(10.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { stateDescription = status }
            .padding(horizontal = 8.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        AgentPicture(null, gnome, name, 40.dp, light)
        Column(Modifier.weight(1f)) {
            Text(name, color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(line, color = colors.textDim, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Icon(DxIcons.ChevronRight, null, tint = colors.textDim, modifier = Modifier.size(16.dp))
    }
}

/** No agent yet: what each kind is, and a way to make one. */
@Composable
private fun EmptyState(operator: Boolean, onDevice: () -> Unit, onServer: () -> Unit) {
    val colors = Gromi.colors
    Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy((-14).dp)) {
            for (id in listOf("bluebell", "toadstool", "seafoam")) {
                gnomeDrawable(id)?.let { Image(painterResource(it), null, Modifier.size(64.dp)) }
            }
        }
        Text(t("Give your guild a gnome that thinks"), color = colors.text, fontFamily = DisplayFamily, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
        Text(
            t("An agent answers when someone @mentions it, replies to it, or uses /ask. You choose the AI model it uses and how much it may spend."),
            color = colors.textMuted,
            fontSize = 13.sp,
            lineHeight = 19.sp,
        )
        KindCard(
            DxIcons.Smartphone,
            t("On this device"),
            null,
            listOf(
                t("Uses your own API key, which never leaves this device."),
                t("Online while Gromi is open."),
                t("A guild admin adds it from that guild's Integrations."),
                t("Can answer your direct messages."),
            ),
            t("Create on this device"),
            onDevice,
        )
        if (operator) {
            KindCard(
                DxIcons.Server,
                t("On this server"),
                t("You run this server"),
                listOf(
                    t("Runs inside this server, so it stays online when your app is closed."),
                    t("The server keeps its key and never sends it back."),
                    t("You pick which guilds get it, or offer it to other guilds' admins."),
                ),
                t("Create on this server"),
                onServer,
            )
        }
    }
}

@Composable
private fun KindCard(icon: ImageVector, title: String, badge: String?, points: List<String>, action: String, onClick: () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(14.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(colors.panel).border(1.dp, colors.border, shape).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(icon, null, tint = colors.accent, modifier = Modifier.size(20.dp))
            Text(title, color = colors.text, fontFamily = DisplayFamily, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
            badge?.let { Badge(it, colors.warn) }
        }
        for (point in points) Text("• $point", color = colors.textMuted, fontSize = 12.sp, lineHeight = 17.sp)
        SmallAction(action, colors.accent, bordered = true, onClick = onClick)
    }
}

@Composable
private fun Badge(text: String, color: Color) {
    Text(
        text.uppercase(),
        color = color,
        fontSize = 9.sp,
        fontWeight = FontWeight.Bold,
        modifier = Modifier.clip(RoundedCornerShape(4.dp)).border(1.dp, color, RoundedCornerShape(4.dp)).padding(horizontal = 5.dp, vertical = 2.dp),
    )
}

/** `status_label`. */
@Composable
private fun statusLabel(light: AgentLight, enabled: Boolean): String = when {
    !enabled -> t("Paused")
    light == AgentLight.On -> t("Online")
    light == AgentLight.Busy -> t("Connecting…")
    else -> t("Not running")
}

/** `device_line`: provider · model. */
@Composable
private fun mineLine(vm: AgentsViewModel, agent: AgentRow): String {
    val provider = vm.panel.presets.firstOrNull { it.preset == agent.preset }?.title.orEmpty()
    return listOf(provider, agent.model.trim()).filter { it.isNotEmpty() }.joinToString(" · ")
}

/** `server_line`: model · N guilds. */
@Composable
private fun serverLine(agent: ServerAgentRow): String {
    val guilds = LocalI18n.current.plural("{0} guild", "{0} guilds", agent.guilds)
    return listOf(agent.model.trim(), guilds).filter { it.isNotEmpty() }.joinToString(" · ")
}

/** One of mine: its page, or its form after Edit; a new one is the form. */
@Composable
private fun MineDetail(vm: AgentsViewModel, pick: AgentPick.Mine, editor: AgentEditor, form: AgentForm) {
    val row = vm.panel.mine.firstOrNull { it.pubkey == pick.pubkey }
    if (pick.pubkey != null && row != null && !vm.editing) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            MinePage(vm, row, form)
        }
        return
    }
    val isNew = pick.pubkey == null
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp)) {
            AgentFields(vm, form, vm.panel.presets, editor.keyPlaceholder, onDevice = true) { DmSection(vm, form) }
        }
        Bar(vm, isNew, hint = null)
    }
}

/** The operator's: its page, or its form after Edit; a new one is the form. */
@Composable
private fun ServerDetail(vm: AgentsViewModel, pick: AgentPick.OnServer, editor: ServerAgentEditor, form: AgentForm) {
    if (pick.pubkey != null && !vm.editing) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            ServerPage(vm, editor, form)
        }
        return
    }
    val isNew = pick.pubkey == null
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(16.dp)) {
            AgentFields(vm, form, vm.panel.serverPresets, editor.keyPlaceholder, onDevice = false, server = editor) { GuildSection(vm, editor) }
        }
        Bar(vm, isNew, hint = if (isNew) t("The key is sent to the server once, when you create it") else null)
    }
}

/** The pinned bar: what went wrong or what to know, Cancel, and Create or Save. */
@Composable
private fun Bar(vm: AgentsViewModel, isNew: Boolean, hint: String?) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    Column(Modifier.fillMaxWidth().background(colors.panelSolid)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(colors.border))
        val note = vm.error?.let { i18n.message(it) } ?: hint
        if (note != null) {
            Text(
                note,
                color = if (vm.error != null) colors.danger else colors.textDim,
                fontSize = 11.sp,
                modifier = Modifier.padding(start = 12.dp, end = 12.dp, top = 8.dp).semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SmallAction(t("Cancel"), colors.textMuted, bordered = false, onClick = vm::cancelEditing)
            PrimaryButton(if (isNew) t("Create agent") else t("Save"), onClick = vm::save, modifier = Modifier.weight(1f), busy = vm.busy, icon = DxIcons.Check)
        }
    }
}

@Composable
private fun PageHead(name: String, picture: String?, gnome: String, light: AgentLight, status: String, line: String) {
    val colors = Gromi.colors
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        AgentPicture(picture, gnome, name, 56.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(name, color = colors.text, fontFamily = DisplayFamily, fontSize = 20.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Light(light)
                Text(status, color = colors.textMuted, fontSize = 12.sp)
            }
            Text(line, color = colors.textDim, fontSize = 11.sp, maxLines = 2)
        }
    }
}

@Composable
private fun MinePage(vm: AgentsViewModel, row: AgentRow, form: AgentForm) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    val light = if (row.enabled) row.light else AgentLight.Off
    PageHead(row.name, form.avatar, row.gnome, light, statusLabel(row.light, row.enabled), mineLine(vm, row) + " · " + t("runs on this device"))
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (row.answerDms) SmallAction(t("Message it"), colors.accent, bordered = true, onClick = vm::message)
        if (row.enabled) {
            SmallAction(t("Pause"), colors.accent, bordered = true) { vm.setEnabled(false) }
        } else {
            SmallAction(t("Resume"), colors.accent, bordered = true) { vm.setEnabled(true) }
        }
        SmallAction(t("Edit"), colors.accent, bordered = true, onClick = vm::startEditing)
    }
    vm.error?.let { Text(i18n.message(it), color = colors.danger, fontSize = 12.sp) }
    val spent = row.runs.map { it.spentToday }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Tile(compactCount(spent.sum()), t("tokens used today"))
        Tile(compactCount(form.dailyTokens), t("tokens a day for each place"))
        Tile(row.runs.size.toString(), t("places it answers"))
    }
    Meter(budgetShare(spent, form.dailyTokens), t("The busiest place's share of today's budget"))
    Hint(t("Resets at midnight UTC · {0} questions per person per hour", form.perMemberPerHour.toString()))
    PlacesBox(t("Where it answers"), t("Add it to another guild from that guild’s Integrations")) {
        if (row.runs.isEmpty()) Hint(t("Nowhere yet. Open a guild's Integrations to add it there."))
        val people = form.dmAllow.lines().count { it.isNotBlank() }
        for (run in row.runs) {
            val dms = run.place == AgentPlace.Dms
            val detail = if (dms) {
                if (people == 0) t("Only you") else i18n.plural("You, and {0} person you added", "You, and {0} people you added", people)
            } else {
                ""
            }
            val usage = t("{0} of {1} tokens today", compactCount(run.spentToday), compactCount(form.dailyTokens))
            PlaceRow(
                if (dms) DxIcons.Chat else DxIcons.Server,
                if (dms) t("Your direct messages") else run.label,
                listOf(detail, run.status, usage).filter { it.isNotEmpty() }.joinToString(" · "),
                run.light,
            ) { vm.stopOn(run.place) }
        }
    }
    DeleteArea(vm, row.name, t("Its keys are erased from this device. Guilds that installed it keep it until an admin uninstalls it."))
}

@Composable
private fun ServerPage(vm: AgentsViewModel, editor: ServerAgentEditor, form: AgentForm) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    val provider = vm.panel.serverPresets.firstOrNull { it.preset == form.preset }?.title.orEmpty()
    val line = listOf(provider, form.model.trim()).filter { it.isNotEmpty() }.joinToString(" · ") + " · " + t("runs inside this server")
    val gnome = vm.panel.server.firstOrNull { it.pubkey == editor.pubkey }?.gnome ?: form.gnome
    PageHead(form.name, form.avatar, gnome, serverLight(editor.online), editor.status.orEmpty(), line)
    SmallAction(t("Edit"), colors.accent, bordered = true, onClick = vm::startEditing)
    Hint(t("Runs inside this server, so it stays online when your app is closed. The server keeps its key and never sends it back."))
    vm.error?.let { Text(i18n.message(it), color = colors.danger, fontSize = 12.sp) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Tile(compactCount(form.dailyTokens), t("tokens a day"))
        Tile(if (editor.guildDailyTokens > 0) compactCount(editor.guildDailyTokens) else "—", t("tokens per guild per day"))
        Tile(editor.guilds.size.toString(), t("guilds it answers in"))
    }
    Hint(t("Resets at midnight UTC · {0} questions per person per hour", form.perMemberPerHour.toString()))
    PlacesBox(t("Where it's available"), if (editor.offered) t("Offered to other guilds' admins") else null) {
        if (editor.guilds.isEmpty()) Hint(t("In no guild yet. Edit it to pick guilds, or offer it to other guilds' admins."))
        for (guildId in editor.guilds) {
            val name = editor.manageable.firstOrNull { it.guildId == guildId }?.name ?: guildId
            PlaceRow(DxIcons.Users, name, "", light = null) { vm.stopServerIn(guildId) }
        }
    }
    DeleteArea(vm, form.name, t("The server stops it, uninstalls it from every guild and erases its key."))
}

@Composable
private fun androidx.compose.foundation.layout.RowScope.Tile(value: String, label: String) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    Column(
        Modifier.weight(1f).clip(shape).background(colors.panel).border(1.dp, colors.border, shape).padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(value, color = colors.text, fontFamily = DisplayFamily, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
        Text(label, color = colors.textDim, fontSize = 10.sp, lineHeight = 13.sp)
    }
}

@Composable
private fun Meter(share: Float, label: String) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(50)
    Box(
        Modifier
            .fillMaxWidth()
            .height(8.dp)
            .clip(shape)
            .background(colors.panel2)
            .semantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(share, 0f..1f)
            },
    ) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(share).background(if (share >= 0.9f) colors.warn else colors.accent))
    }
}

@Composable
private fun PlacesBox(title: String, note: String?, content: @Composable () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).border(1.dp, colors.border, shape).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(title, color = colors.text, fontFamily = DisplayFamily, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        note?.let { Hint(it) }
        content()
    }
}

@Composable
private fun PlaceRow(icon: ImageVector, title: String, line: String, light: AgentLight?, onStop: () -> Unit) {
    val colors = Gromi.colors
    Row(Modifier.fillMaxWidth().heightIn(min = TouchTarget), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box {
            Icon(icon, null, tint = colors.textMuted, modifier = Modifier.size(18.dp))
            if (light != null) Light(light, Modifier.align(Alignment.BottomEnd).offset(x = 3.dp, y = 3.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, color = colors.text, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (line.isNotEmpty()) Text(line, color = colors.textDim, fontSize = 11.sp, maxLines = 2)
        }
        SmallAction(t("Stop here"), colors.textMuted, bordered = true, onClick = onStop)
    }
}

@Composable
private fun DeleteArea(vm: AgentsViewModel, name: String, explanation: String) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).border(1.dp, colors.danger.copy(alpha = 0.4f), shape).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(t("Delete {0}", name), color = colors.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        Hint(explanation)
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (vm.confirmDelete) {
                SmallAction(t("Cancel"), colors.textMuted, bordered = false, onClick = vm::cancelDelete)
                SmallAction(t("Delete for good"), colors.danger, bordered = true, onClick = vm::delete)
            } else {
                SmallAction(t("Delete"), colors.danger, bordered = true, onClick = vm::askDelete)
            }
        }
    }
}
