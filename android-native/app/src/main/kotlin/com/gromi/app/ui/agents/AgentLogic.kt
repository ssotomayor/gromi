package com.gromi.app.ui.agents

import com.gromi.app.model.AgentForm
import com.gromi.app.model.AgentLight
import com.gromi.app.model.AgentPreset
import com.gromi.app.model.PresetChoice

/** `dot`: which of the theme's colours a status light is. */
enum class LightTone { Dim, Warn, Success, Danger }

fun lightTone(light: AgentLight): LightTone = when (light) {
    AgentLight.Off -> LightTone.Dim
    AgentLight.Busy -> LightTone.Warn
    AgentLight.On -> LightTone.Success
    AgentLight.Failed -> LightTone.Danger
}

/** A server agent has no runs, only whether the server says it is online. */
fun serverLight(online: Boolean): AgentLight = if (online) AgentLight.On else AgentLight.Busy

/** Which agent the panel shows; a null key is a new one. */
sealed interface AgentPick {
    data class Mine(val pubkey: String?) : AgentPick

    data class OnServer(val pubkey: String?) : AgentPick
}

/** The provider select's `onchange`: a different preset brings its own address and model. */
fun withPreset(form: AgentForm, choice: PresetChoice): AgentForm =
    if (form.preset == choice.preset) form else form.copy(preset = choice.preset, baseUrl = choice.baseUrl, model = choice.defaultModel)

/** A number field as typed: kept only when it parses, and never under [min]. */
fun typedCount(text: String, min: Long): Long? = text.trim().toLongOrNull()?.coerceAtLeast(min)

/** 38, 12k, 1.5M: a token count at a glance, as the desktop page writes it. */
fun compactCount(n: Long): String {
    fun short(v: Double, unit: String): String {
        val text = if (v < 10) "%.1f".format(java.util.Locale.ROOT, v) else "%.0f".format(java.util.Locale.ROOT, v)
        return text.removeSuffix(".0") + unit
    }
    return when {
        n < 1_000 -> n.toString()
        n < 1_000_000 -> short(n / 1_000.0, "k")
        else -> short(n / 1_000_000.0, "M")
    }
}

/** The busiest place's share of its day, 0 to 1: the budget is per place. */
fun budgetShare(spent: List<Long>, dailyTokens: Long): Float =
    ((spent.maxOrNull() ?: 0L).toFloat() / dailyTokens.coerceAtLeast(1)).coerceIn(0f, 1f)

/**
 * [AgentForm] as saved state holds it. A picture just cropped is a `data:` URL of up to 2 MiB,
 * past what a Bundle may carry, so a recreated editor shows it unpicked rather than crash.
 */
object AgentFormCodec {
    private const val FIELDS = 14

    fun encode(form: AgentForm): ArrayList<String> = arrayListOf(
        form.name, form.prompt, form.preset.name, form.model, form.baseUrl, form.acpCommand,
        form.perMemberPerHour.toString(), form.dailyTokens.toString(), form.answerDms.toString(), form.dmAllow,
        keptPicture(form.avatar), keptPicture(form.banner), form.bio, form.gnome,
    )

    fun decode(parts: List<String>): AgentForm? {
        if (parts.size != FIELDS) return null
        val preset = AgentPreset.entries.firstOrNull { it.name == parts[2] } ?: return null
        return AgentForm(
            name = parts[0],
            prompt = parts[1],
            preset = preset,
            model = parts[3],
            baseUrl = parts[4],
            acpCommand = parts[5],
            perMemberPerHour = parts[6].toIntOrNull() ?: return null,
            dailyTokens = parts[7].toLongOrNull() ?: return null,
            answerDms = parts[8].toBoolean(),
            dmAllow = parts[9],
            avatar = parts[10].ifEmpty { null },
            banner = parts[11].ifEmpty { null },
            bio = parts[12],
            gnome = parts[13],
        )
    }

    private fun keptPicture(value: String?): String = value?.takeUnless { it.startsWith("data:") }.orEmpty()
}
