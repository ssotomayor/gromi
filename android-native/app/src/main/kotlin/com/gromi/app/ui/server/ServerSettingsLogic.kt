package com.gromi.app.ui.server

import com.gromi.app.model.CleanupOutcome
import com.gromi.app.model.ServerSettingsAsk
import com.gromi.app.model.ServerSettingsForm
import com.gromi.app.model.StorageCleanup
import com.gromi.app.ui.guild.mbText

/** The dialog's sections, in its order. */
enum class ServerSection { Identity, Guilds, Apps, Storage, Uploads }

/** A number emptied while its limit is on: refused by the core, where blank would mean no limit. */
const val UNSET = "-"

fun numberTyped(typed: String, decimal: Boolean): String =
    typed.filter { it in '0'..'9' || (decimal && (it == '.' || it == ',')) }.ifEmpty { UNSET }

/** An upload size is typed in MB and kept in KB. */
fun kbOf(mb: String): String =
    mb.replace(',', '.').toBigDecimalOrNull()?.movePointRight(3)?.toLong()?.toString() ?: UNSET

fun mbTyped(kb: String): String = kb.toLongOrNull()?.let(::mbText) ?: kb

/** The sections whose fields differ from what the server holds; Apps applies at once. */
fun unsavedSections(saved: ServerSettingsForm?, typed: ServerSettingsForm): List<ServerSection> {
    if (saved == null || saved == typed) return emptyList()
    fun moved(vararg fields: (ServerSettingsForm) -> Any) = fields.any { it(saved) != it(typed) }
    return ServerSection.entries.filter {
        when (it) {
            ServerSection.Identity -> moved({ f -> f.name }, { f -> f.description }, { f -> f.listedPublic }, { f -> f.lat }, { f -> f.lon })
            ServerSection.Guilds -> moved({ f -> f.maxGuilds }, { f -> f.maxTotalGuilds }, { f -> f.operatorsOnly })
            ServerSection.Apps -> false
            ServerSection.Storage -> moved({ f -> f.mediaMb }, { f -> f.fileDays }, { f -> f.imageDays }, { f -> f.messageDays }, { f -> f.deleteOldest })
            ServerSection.Uploads -> moved({ f -> f.uploadKb }, { f -> f.avatarKb }, { f -> f.stickerKb })
        }
    }
}

/** What Free up space would do with these kinds on, or null with nothing to delete. */
fun cleanupOutcome(found: StorageCleanup, pictures: Boolean, files: Boolean): CleanupOutcome? {
    val count = (if (pictures) found.images else 0) + (if (files) found.files else 0)
    return when {
        count == 0 -> null
        pictures && files -> found.both
        pictures -> found.onlyImages
        else -> found.onlyFiles
    }
}

/** Whether going on with [ask] deletes anything, [free] being the choice under a lower limit. */
fun asksToDelete(ask: ServerSettingsAsk, free: Boolean): Boolean =
    ask.historyDays != null || ask.imageDays != null || ask.fileDays != null || ask.over?.let { free || it.alwaysFrees } == true

/**
 * `SettingsForm` is keyed by what the server holds: a save, or another operator's, starts the form
 * again from it. [before] null is a recreated sheet, whose form as typed is kept.
 */
fun adoptSaved(before: ServerSettingsForm?, next: ServerSettingsForm?, typed: ServerSettingsForm?): ServerSettingsForm? = when {
    next == null -> typed
    before == null -> typed ?: next
    next != before -> next
    else -> typed ?: next
}

/** [ServerSettingsForm] as saved state holds it. */
object ServerFormCodec {
    private const val FIELDS = 16

    fun encode(f: ServerSettingsForm): ArrayList<String> = arrayListOf(
        f.name, f.description, f.listedPublic.toString(), f.lat, f.lon, f.mediaMb, f.uploadKb, f.avatarKb,
        f.stickerKb, f.fileDays, f.messageDays, f.maxGuilds, f.maxTotalGuilds, f.operatorsOnly.toString(), f.imageDays, f.deleteOldest.toString(),
    )

    fun decode(p: List<String>): ServerSettingsForm? {
        if (p.size != FIELDS) return null
        return ServerSettingsForm(
            name = p[0],
            description = p[1],
            listedPublic = p[2].toBoolean(),
            lat = p[3],
            lon = p[4],
            mediaMb = p[5],
            uploadKb = p[6],
            avatarKb = p[7],
            stickerKb = p[8],
            fileDays = p[9],
            imageDays = p[14],
            messageDays = p[10],
            deleteOldest = p[15].toBoolean(),
            maxGuilds = p[11],
            maxTotalGuilds = p[12],
            operatorsOnly = p[13].toBoolean(),
        )
    }
}
