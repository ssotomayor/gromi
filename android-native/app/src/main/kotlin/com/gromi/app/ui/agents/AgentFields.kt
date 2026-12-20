package com.gromi.app.ui.agents

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gromi.app.R
import com.gromi.app.i18n.LocalI18n
import com.gromi.app.i18n.t
import com.gromi.app.media.PictureSource
import com.gromi.app.model.AgentForm
import com.gromi.app.model.AgentLight
import com.gromi.app.model.AgentPreset
import com.gromi.app.model.CropShape
import com.gromi.app.model.PresetChoice
import com.gromi.app.model.ServerAgentEditor
import com.gromi.app.theme.DisplayFamily
import com.gromi.app.theme.Gromi
import com.gromi.app.theme.MonoFamily
import com.gromi.app.ui.components.Disclosure
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.DxTextField
import com.gromi.app.ui.components.Picture
import com.gromi.app.ui.components.SwitchRow
import com.gromi.app.ui.components.TouchTarget
import com.gromi.app.ui.components.initialOf
import com.gromi.app.ui.guild.Hint
import com.gromi.app.ui.guild.SectionLabel
import com.gromi.app.ui.guild.SmallAction
import com.gromi.app.ui.settings.CheckRow

/** `dot`: a status light in the theme's colour for it. */
@Composable
internal fun Light(light: AgentLight, modifier: Modifier = Modifier) {
    val colors = Gromi.colors
    val color = when (lightTone(light)) {
        LightTone.Dim -> colors.textDim
        LightTone.Warn -> colors.warn
        LightTone.Success -> colors.success
        LightTone.Danger -> colors.danger
    }
    Box(modifier.size(8.dp).clip(CircleShape).background(color))
}

/** `client/assets/brand/agent-gnomes`, copied to `res/drawable-nodpi`; null for an id this build lacks. */
internal fun gnomeDrawable(id: String): Int? = when (id) {
    "bluebell" -> R.drawable.agent_gnome_bluebell
    "violet" -> R.drawable.agent_gnome_violet
    "toadstool" -> R.drawable.agent_gnome_toadstool
    "seafoam" -> R.drawable.agent_gnome_seafoam
    "soot" -> R.drawable.agent_gnome_soot
    "ember" -> R.drawable.agent_gnome_ember
    "blossom" -> R.drawable.agent_gnome_blossom
    "sky" -> R.drawable.agent_gnome_sky
    "wine" -> R.drawable.agent_gnome_wine
    else -> null
}

/** `Pic`: an uploaded [picture], else the [gnome] it wears, else its initial; [light] in the corner. */
@Composable
internal fun AgentPicture(picture: String?, gnome: String, name: String, size: Dp, light: AgentLight? = null) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(size / 4)
    val source = remember(picture) { PictureSource.of(picture) }
    val drawable = gnomeDrawable(gnome)
    Box(Modifier.size(size)) {
        Box(Modifier.fillMaxSize().clip(shape).background(colors.panel2).border(1.dp, colors.border, shape), contentAlignment = Alignment.Center) {
            when {
                source != null -> Picture(source, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, still = true)
                drawable != null -> Image(painterResource(drawable), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                else -> Text(initialOf(name.trim()), color = colors.textMuted, fontFamily = DisplayFamily, fontSize = (size.value * 0.4f).sp)
            }
        }
        if (light != null) {
            Light(light, Modifier.align(Alignment.BottomEnd).offset(x = 2.dp, y = 2.dp).border(2.dp, colors.panelSolid, CircleShape))
        }
    }
}

/** A titled part of the form: icon, name and what it is for, then [content]. */
@Composable
internal fun FormSection(icon: ImageVector, title: String, sub: String, content: @Composable () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(colors.panel).border(1.dp, colors.border, shape).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(Modifier.size(32.dp).clip(RoundedCornerShape(8.dp)).background(colors.accentSoft), contentAlignment = Alignment.Center) {
                Icon(icon, null, tint = colors.accent, modifier = Modifier.size(16.dp))
            }
            Column {
                Text(title, color = colors.text, fontFamily = DisplayFamily, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
                Text(sub, color = colors.textDim, fontSize = 11.sp)
            }
        }
        content()
    }
}

/**
 * The editor, both kinds, in the desktop's order: who it is, Personality, Model, Budget, then
 * [middle] (direct messages, or guilds), the profile card, its preview and Try it.
 */
@Composable
internal fun AgentFields(
    vm: AgentsViewModel,
    form: AgentForm,
    presets: List<PresetChoice>,
    keyPlaceholder: String,
    onDevice: Boolean,
    server: ServerAgentEditor? = null,
    middle: @Composable () -> Unit,
) {
    val gnomes = remember { vm.core.agentGnomes() }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Identity(vm, form, onDevice, gnomes.map { it.id to it.name })
        FormSection(DxIcons.Edit, t("Personality"), t("Who it is and how it should answer")) {
            DxTextField(
                form.prompt,
                { typed -> vm.edit { it.copy(prompt = typed) } },
                placeholder = t("Who it is and how it should answer."),
                singleLine = false,
                minLines = 3,
                fontSize = 13f,
            )
            Chips(vm)
        }
        FormSection(DxIcons.Bot, t("Model"), t("Where its answers come from")) {
            ProviderCards(presets, form.preset, vm::choosePreset)
            ModelFields(vm, form, presets.firstOrNull { it.preset == form.preset }, keyPlaceholder, onDevice)
        }
        FormSection(DxIcons.Sliders, t("Budget"), t("So a busy night doesn't run up the bill")) {
            Stepper(t("Questions per person per hour"), form.perMemberPerHour.toLong(), min = 1L, step = 1L) { n ->
                vm.edit { it.copy(perMemberPerHour = n.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()) }
            }
            Stepper(t("Tokens per day"), form.dailyTokens, min = 1_000L, step = 10_000L) { n -> vm.edit { it.copy(dailyTokens = n) } }
            if (server != null) {
                Stepper(t("Tokens per guild per day"), vm.guildDailyTokens, min = 0L, step = 10_000L, hint = t("0 = no limit"), onValue = vm::typeGuildTokens)
            }
            val answers = remember(form.dailyTokens) { vm.core.agentAnswersADay(form.dailyTokens) }
            Hint(t("About {0} average answers a day. When it runs out, it says so and waits for tomorrow (UTC).", answers.toString()))
        }
        middle()
        ProfileCard(vm, form, gnomes.firstOrNull { it.id == form.gnome }?.banner)
        Preview(vm, form, gnomes.firstOrNull { it.id == form.gnome }?.banner)
        TryIt(vm, form)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Identity(vm: AgentsViewModel, form: AgentForm, onDevice: Boolean, gnomes: List<Pair<String, String>>) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier
                    .clip(RoundedCornerShape(18.dp))
                    .clickable(role = Role.Button) { vm.pickPicture(CropShape.Square) }
                    .semantics { contentDescription = i18n.t("Upload a picture") },
            ) {
                AgentPicture(form.avatar, form.gnome, form.name, 72.dp)
                Box(
                    Modifier.align(Alignment.BottomEnd).size(26.dp).clip(CircleShape).background(colors.accent),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(DxIcons.Image, null, tint = colors.onAccent, modifier = Modifier.size(14.dp))
                }
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                SectionLabel(t("Name"))
                DxTextField(
                    form.name,
                    { typed -> if (typed.length <= NAME_CHARS) vm.edit { it.copy(name = typed) } },
                    placeholder = t("Pip, Oracle, Old Gus…"),
                    fontSize = 15f,
                )
            }
        }
        RunsChip(onDevice)
        SectionLabel(t("Default look"))
        FlowRow(
            Modifier.fillMaxWidth().semantics { contentDescription = i18n.t("Default gnome") },
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            for ((id, name) in gnomes) {
                val chosen = form.avatar == null && form.gnome == id
                val shape = RoundedCornerShape(10.dp)
                Box(
                    Modifier
                        .size(TouchTarget)
                        .clip(shape)
                        .border(if (chosen) 2.dp else 1.dp, if (chosen) colors.accent else colors.border, shape)
                        .selectable(selected = chosen, role = Role.RadioButton) { vm.wearGnome(id) }
                        .semantics { contentDescription = i18n.t("{0} gnome", name) },
                    contentAlignment = Alignment.Center,
                ) {
                    gnomeDrawable(id)?.let { Image(painterResource(it), null, Modifier.fillMaxSize().padding(3.dp)) }
                }
            }
        }
        if (form.avatar != null) SmallAction(t("Clear picture"), colors.textDim, bordered = false) { vm.edit { it.copy(avatar = null) } }
        vm.pictureNote?.let { Hint(i18n.message(it), colors.warn) }
    }
}

@Composable
internal fun RunsChip(onDevice: Boolean) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(50)
    Row(
        Modifier.clip(shape).background(colors.panel2).border(1.dp, colors.border, shape).padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(if (onDevice) DxIcons.Smartphone else DxIcons.Server, null, tint = colors.textMuted, modifier = Modifier.size(13.dp))
        Text(if (onDevice) t("Runs on this device") else t("Runs inside this server"), color = colors.textMuted, fontSize = 11.sp)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Chips(vm: AgentsViewModel) {
    val colors = Gromi.colors
    val chips = remember { vm.core.agentInstructionChips() }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for (chip in chips) {
            val shape = RoundedCornerShape(50)
            Row(
                Modifier
                    .heightIn(min = 36.dp)
                    .clip(shape)
                    .border(1.dp, colors.border, shape)
                    .clickable(role = Role.Button) { vm.addInstruction(chip) }
                    .padding(horizontal = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(DxIcons.Plus, null, tint = colors.textMuted, modifier = Modifier.size(12.dp))
                Text(chip.label, color = colors.textMuted, fontSize = 12.sp)
            }
        }
    }
}

/** `Preset::offered` as cards, two a row: what the core lists, never a list of our own. */
@Composable
private fun ProviderCards(presets: List<PresetChoice>, chosen: AgentPreset, onPick: (PresetChoice) -> Unit) {
    val colors = Gromi.colors
    Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (pair in presets.chunked(2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (choice in pair) {
                    val on = choice.preset == chosen
                    val shape = RoundedCornerShape(10.dp)
                    Column(
                        Modifier
                            .weight(1f)
                            .heightIn(min = 64.dp)
                            .clip(shape)
                            .background(if (on) colors.accentSoft else colors.panelSolid)
                            .border(if (on) 2.dp else 1.dp, if (on) colors.accent else colors.border, shape)
                            .selectable(selected = on, role = Role.RadioButton) { onPick(choice) }
                            .padding(10.dp),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Text(choice.title, color = colors.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(choice.blurb, color = colors.textDim, fontSize = 11.sp, maxLines = 2)
                    }
                }
                if (pair.size == 1) Box(Modifier.weight(1f))
            }
        }
    }
}

@Composable
private fun ModelFields(vm: AgentsViewModel, form: AgentForm, preset: PresetChoice?, keyPlaceholder: String, onDevice: Boolean) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    Labelled(t("Model")) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            DxTextField(form.model, { typed -> vm.edit { it.copy(model = typed) } }, Modifier.weight(1f), fontFamily = MonoFamily, fontSize = 12f)
            SmallAction(t("Models"), colors.accent, bordered = true, enabled = !vm.busy, onClick = vm::listModels)
        }
    }
    if (vm.models.isNotEmpty()) ModelChoices(vm.models) { picked -> vm.edit { it.copy(model = picked) } }
    val address = preset?.editableAddress == true
    if (address) {
        Labelled(t("Address")) {
            DxTextField(
                form.baseUrl,
                { typed -> vm.edit { it.copy(baseUrl = typed) } },
                placeholder = "http://127.0.0.1:11434/v1",
                fontFamily = MonoFamily,
                fontSize = 12f,
            )
        }
    }
    Labelled(if (address) t("API key") + " · " + t("optional") else t("API key")) {
        SecretField(vm.apiKey, vm::typeKey, keyPlaceholder, t("API key"))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Icon(DxIcons.Lock, null, tint = colors.textDim, modifier = Modifier.size(11.dp))
            Hint(if (onDevice) t("Stays on this device. Never sent to a Gromi server.") else t("Kept by the server. It never sends it back, not even to you."))
        }
    }
    val disclosed = remember(form.preset, form.baseUrl) { vm.core.agentDisclosed(form.preset, form.baseUrl) }
    val shape = RoundedCornerShape(10.dp)
    val quoted = "“" + i18n.t("Sends what it reads to {0}", disclosed) + "”"
    val notice = i18n.t("Members see {0} wherever it’s installed, and under every answer.", "\u0001")
    Row(
        Modifier.fillMaxWidth().clip(shape).background(colors.accentSoft).padding(10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(DxIcons.Eye, null, tint = colors.accent, modifier = Modifier.size(14.dp))
        Text(
            buildAnnotatedString {
                append(notice.substringBefore("\u0001"))
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(quoted) }
                append(notice.substringAfter("\u0001", ""))
            },
            color = colors.text,
            fontSize = 12.sp,
            lineHeight = 17.sp,
            modifier = Modifier.weight(1f),
        )
    }
}

/** The model `datalist`: what Models found, one tap to take it. */
@Composable
private fun ModelChoices(models: List<String>, onPick: (String) -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(4.dp)
    Column(Modifier.fillMaxWidth().clip(shape).border(1.dp, colors.border, shape).padding(vertical = 4.dp)) {
        for (model in models) {
            Text(
                model,
                color = colors.text,
                fontSize = 12.sp,
                fontFamily = MonoFamily,
                modifier = Modifier.fillMaxWidth().heightIn(min = TouchTarget).clickable(role = Role.Button) { onPick(model) }.padding(horizontal = 10.dp, vertical = 14.dp),
            )
        }
    }
}

/** A count with − and +; typing keeps the last good value, and leaving it under [min] is raised on save. */
@Composable
private fun Stepper(label: String, value: Long, min: Long, step: Long, hint: String? = null, onValue: (Long) -> Unit) {
    Labelled(if (hint != null) "$label · $hint" else label) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            StepButton("−", t("Less"), enabled = value > min) { onValue((value - step).coerceAtLeast(min)) }
            Box(Modifier.weight(1f)) { CountField(value, min, onValue) }
            StepButton("+", t("More"), enabled = true) { onValue(value + step) }
        }
    }
}

@Composable
private fun StepButton(glyph: String, label: String, enabled: Boolean, onClick: () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(10.dp)
    Box(
        Modifier
            .size(TouchTarget)
            .clip(shape)
            .border(1.dp, colors.border, shape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Text(glyph, color = if (enabled) colors.text else colors.textDim, fontSize = 18.sp)
    }
}

@Composable
private fun ProfileCard(vm: AgentsViewModel, form: AgentForm, gnomeBanner: String?) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    FormSection(DxIcons.Image, t("Profile card"), t("Picture, banner and bio")) {
        val shape = RoundedCornerShape(10.dp)
        Box(
            Modifier
                .fillMaxWidth()
                .height(84.dp)
                .clip(shape)
                .background(colors.panel2)
                .border(1.dp, colors.border, shape)
                .clickable(role = Role.Button) { vm.pickPicture(CropShape.Banner) }
                .semantics { contentDescription = i18n.t("Banner…") },
            contentAlignment = Alignment.Center,
        ) {
            Banner(form.banner ?: gnomeBanner)
            Text(t("Banner…"), color = colors.text, fontSize = 12.sp, modifier = Modifier.clip(RoundedCornerShape(6.dp)).background(colors.panelSolid).padding(horizontal = 8.dp, vertical = 4.dp))
        }
        if (form.banner != null) SmallAction(t("Clear banner"), colors.textDim, bordered = false) { vm.edit { it.copy(banner = null) } }
        DxTextField(
            form.bio,
            { typed -> if (typed.codePointCount(0, typed.length) <= BIO_CHARS) vm.edit { it.copy(bio = typed) } },
            placeholder = t("Bio on its profile card…"),
            singleLine = false,
            minLines = 2,
            fontSize = 13f,
        )
        Hint(t("Guilds show this look unless they give the agent one of their own in Integrations."))
    }
}

@Composable
internal fun Banner(value: String?) {
    val source = remember(value) { PictureSource.of(value) }
    if (source != null) Picture(source, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, still = true)
}

/** The right column on the desktop: the card members will open, as the form stands. */
@Composable
private fun Preview(vm: AgentsViewModel, form: AgentForm, gnomeBanner: String?) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(14.dp)
    val disclosed = remember(form.preset, form.baseUrl) { vm.core.agentDisclosed(form.preset, form.baseUrl) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        SectionLabel(t("Profile card preview"))
        Column(Modifier.fillMaxWidth().clip(shape).background(colors.panelSolid).border(1.dp, colors.border, shape)) {
            Box(Modifier.fillMaxWidth().height(72.dp).background(colors.panel2)) { Banner(form.banner ?: gnomeBanner) }
            Column(Modifier.padding(horizontal = 14.dp).offset(y = (-24).dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                AgentPicture(form.avatar, form.gnome, form.name, 56.dp)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(form.name.trim().ifEmpty { t("New agent") }, color = colors.text, fontFamily = DisplayFamily, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                    Text(t("Agent").uppercase(), color = colors.violet, fontSize = 9.sp, fontWeight = FontWeight.Bold, modifier = Modifier.clip(RoundedCornerShape(4.dp)).background(colors.panel2).padding(horizontal = 5.dp, vertical = 2.dp))
                }
                if (form.bio.isNotBlank()) Text(form.bio.trim(), color = colors.textMuted, fontSize = 12.sp)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    Icon(DxIcons.Eye, null, tint = colors.textDim, modifier = Modifier.size(11.dp))
                    Text(t("Sends what it reads to {0}", disclosed), color = colors.textDim, fontSize = 11.sp)
                }
            }
        }
    }
}

/** `TryIt`: one awaited reply, as if someone mentioned it; nothing is posted. */
@Composable
private fun TryIt(vm: AgentsViewModel, form: AgentForm) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    Column(
        Modifier.fillMaxWidth().clip(shape).border(1.dp, colors.border, shape).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(t("Try it"), color = colors.text, fontFamily = DisplayFamily, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
            Text(t("Only you see this"), color = colors.textDim, fontSize = 11.sp)
        }
        Column(Modifier.semantics { liveRegion = LiveRegionMode.Polite }, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            vm.asked?.let { q ->
                Text(q, color = colors.onAccent, fontSize = 13.sp, modifier = Modifier.align(Alignment.End).widthIn(max = 280.dp).clip(RoundedCornerShape(12.dp)).background(colors.accent).padding(10.dp))
            }
            val reply = vm.reply
            if (reply != null || (vm.busy && vm.asked != null)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    AgentPicture(form.avatar, form.gnome, form.name, 28.dp)
                    Text(reply?.text ?: "…", color = colors.text, fontSize = 13.sp, modifier = Modifier.weight(1f).clip(RoundedCornerShape(12.dp)).background(colors.panel2).padding(10.dp))
                }
            }
            if (reply != null) {
                Text(
                    t("{0} tokens · {1} s · not posted anywhere", reply.tokens.toString(), "%.1f".format(java.util.Locale.ROOT, vm.replySeconds)),
                    color = colors.textDim,
                    fontSize = 10.sp,
                    fontFamily = MonoFamily,
                )
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            DxTextField(vm.question, vm::typeQuestion, Modifier.weight(1f), placeholder = t("Ask something, as if you mentioned it"), fontSize = 13f)
            SmallAction(t("Send"), colors.accent, bordered = true, enabled = !vm.busy, onClick = vm::tryIt)
        }
    }
}

/** Direct messages: mine only. */
@Composable
internal fun DmSection(vm: AgentsViewModel, form: AgentForm) {
    FormSection(DxIcons.Chat, t("Direct messages"), t("Optional")) {
        SwitchRow(
            t("Answer my direct messages"),
            form.answerDms,
            { on -> vm.edit { it.copy(answerDms = on) } },
            subtitle = t("It reads and answers over your DM relays while this app is open, and ignores everyone else."),
        )
        if (form.answerDms) {
            Disclosure(
                initiallyOpen = form.dmAllow.isNotBlank(),
                summary = { Text(t("Also answer these people (one key per line)"), color = Gromi.colors.textMuted, fontSize = 12.sp) },
            ) {
                DxTextField(
                    form.dmAllow,
                    { typed -> vm.edit { it.copy(dmAllow = typed) } },
                    placeholder = "npub1…",
                    singleLine = false,
                    minLines = 2,
                    fontFamily = MonoFamily,
                    fontSize = 12f,
                )
            }
        }
    }
}

/** Where a server agent is available: the guilds I manage, and the offer to other admins. */
@Composable
internal fun GuildSection(vm: AgentsViewModel, editor: ServerAgentEditor) {
    val i18n = LocalI18n.current
    FormSection(DxIcons.Globe, t("Where it's available"), t("Guilds on this server")) {
        for (guild in editor.manageable) {
            val members = if (guild.members > 0) " · " + i18n.plural("{0} member", "{0} members", guild.members) else ""
            CheckRow(guild.name + members, guild.guildId in vm.guilds, { on -> vm.toggleGuild(guild.guildId, on) }, size = 13f)
        }
        Hint(t("Only guilds you manage are listed."))
        SwitchRow(
            t("Offer it to other guilds' admins"),
            vm.offered,
            vm::offerToOthers,
            subtitle = t("They see it under “Offered by this server” in Integrations and can add it themselves."),
        )
    }
}

@Composable
internal fun Labelled(label: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        SectionLabel(label)
        content()
    }
}

/** A typed number that keeps its last good value while half-written, as `type=number` does. */
@Composable
internal fun CountField(value: Long, min: Long, onValue: (Long) -> Unit) {
    var text by rememberSaveable(value) { mutableStateOf(value.toString()) }
    DxTextField(
        text,
        { typed ->
            text = typed
            typedCount(typed, min)?.let(onValue)
        },
        fontSize = 13f,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
    )
}

/** `type=password` with a show toggle: what is typed never leaves the view model's memory. */
@Composable
private fun SecretField(value: String, onValueChange: (String) -> Unit, placeholder: String, label: String) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    var shown by remember { mutableStateOf(false) }
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val shape = RoundedCornerShape(8.dp)
    Row(
        Modifier.fillMaxWidth().border(1.dp, if (focused) colors.accent else colors.edge, shape),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            modifier = Modifier.weight(1f).heightIn(min = TouchTarget).semantics { contentDescription = label },
            textStyle = TextStyle(color = colors.text, fontFamily = MonoFamily, fontSize = 12.sp),
            cursorBrush = SolidColor(colors.accent),
            singleLine = true,
            visualTransformation = if (shown) VisualTransformation.None else PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
            interactionSource = interaction,
            decorationBox = { field ->
                Box(Modifier.padding(12.dp)) {
                    if (value.isEmpty()) Text(placeholder, color = colors.textDim, fontSize = 12.sp)
                    field()
                }
            },
        )
        Box(
            Modifier
                .size(TouchTarget)
                .clickable(role = Role.Switch) { shown = !shown }
                .semantics {
                    contentDescription = i18n.t("Show the key")
                    selected = shown
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(DxIcons.Eye, null, tint = if (shown) colors.accent else colors.textDim, modifier = Modifier.size(16.dp))
        }
    }
}

/** `maxlength: 32` on the name, and `protocol::MAX_BIO_CHARS`. */
private const val NAME_CHARS = 32
private const val BIO_CHARS = 280
