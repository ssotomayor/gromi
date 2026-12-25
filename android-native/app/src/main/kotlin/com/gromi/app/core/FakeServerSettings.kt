package com.gromi.app.core

import com.gromi.app.model.AppsPolicy
import com.gromi.app.model.ConnectionStatus
import com.gromi.app.model.GuildChoice
import com.gromi.app.model.ServerAppsTab
import com.gromi.app.model.ServerSettingPins
import com.gromi.app.model.CleanupOutcome
import com.gromi.app.model.ServerSettingsAsk
import com.gromi.app.model.ServerSettingsChanges
import com.gromi.app.model.StorageCleanup
import com.gromi.app.model.StorageLevel
import com.gromi.app.model.StorageOver
import com.gromi.app.model.StorageOverview
import com.gromi.app.model.StoragePart
import com.gromi.app.model.ServerSettingsForm
import com.gromi.app.model.ServerSettingsSnapshot
import com.gromi.app.ui.workspace.pubkeyFromInput
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * [FakeCore]'s Server Settings: what the operator's server holds, a location pinned by the host
 * form, limits whose drop must be confirmed, storage that can be freed, and the apps policy.
 */
internal class FakeServerSettings(
    private val scope: CoroutineScope,
    private val workspace: FakeWorkspace,
    private val apps: FakeApps,
    private val connection: StateFlow<ConnectionStatus>,
    private val operator: () -> Boolean,
) {
    private var saved = SAMPLE
    private var loaded = false
    private var appsLoaded = false
    private var policy = AppsPolicy.Open
    private var imagesMb = 331L
    private var filesMb = 84L
    private var cleaned: StorageCleanup? = null
    private val approved = mutableListOf<String>()
    private val banned = mutableListOf(FakeApps.CURATOR_KEY)
    private val revision = MutableStateFlow(0L)

    private fun bump() = revision.update { it + 1 }

    val snapshot: StateFlow<ServerSettingsSnapshot?> =
        combine(revision, connection, workspace.guilds, apps.changes) { _, _, _, _ -> snapshotOf() }
            .stateIn(scope, SharingStarted.Eagerly, snapshotOf())

    fun clear() {
        loaded = false
        appsLoaded = false
        bump()
    }

    fun open() {
        if (!shown()) return
        scope.launch {
            delay(FETCH)
            loaded = true
            bump()
            delay(FETCH)
            appsLoaded = true
            bump()
        }
    }

    private fun shown(): Boolean = operator() && connection.value == ConnectionStatus.Ready

    private fun snapshotOf(): ServerSettingsSnapshot? {
        if (!shown()) return null
        val guilds = workspace.guilds.value
        val current = workspace.serverDefault
        val default = guilds.firstOrNull { it.id == current }
        val unlisted = when {
            current == null -> null
            default == null -> "A guild you're not in"
            workspace.isPublic(default.id) -> null
            else -> "${default.name} (private: newcomers land nowhere)"
        }
        return ServerSettingsSnapshot(
            form = saved.takeIf { loaded },
            pinned = ServerSettingPins(location = true),
            pinHint = "Set in the form you host from; change it there next time you host.",
            publishes = true,
            mediaMinMb = 16,
            storage = storage().takeIf { loaded },
            cleanup = cleaned,
            defaultGuild = current,
            defaultChoices = guilds.filter { workspace.isPublic(it.id) }.map { GuildChoice(it.id, it.name) },
            unlistedDefault = unlisted,
            privateDefault = default != null && !workspace.isPublic(default.id),
            apps = if (appsLoaded) {
                ServerAppsTab(policy, approved.toList(), banned.toList(), apps.everyInstall())
            } else {
                null
            },
        )
    }

    fun changes(form: ServerSettingsForm): Result<ServerSettingsChanges> {
        if (!shown()) return Result.failure(CoreError(FakeAgents.NOT_OPERATOR))
        if (!loaded) return Result.failure(CoreError(NOT_LOADED))
        return Result.success(ServerSettingsChanges(dirty = form != saved, ask = if (parse(form) == null) ask(form) else null))
    }

    private fun usedMb() = imagesMb + filesMb + OTHER_MB

    private fun storage(): StorageOverview {
        val limit = saved.mediaMb.trim().toLongOrNull() ?: 1L
        val used = usedMb()
        val part = { label: String, mb: Long -> StoragePart(label, "$mb MB", mb.toFloat() / maxOf(limit, used)) }
        val percent = (used * 100 / limit).toInt()
        val level = when {
            saved.deleteOldest || percent < 80 -> StorageLevel.Ok
            percent >= 99 -> StorageLevel.Full
            else -> StorageLevel.Near
        }
        return StorageOverview(
            "$used MB", "$limit MB", percent, level,
            listOf(part("Chat pictures", imagesMb), part("Chat files", filesMb), part("Avatars and banners", 22), part("Emojis and sounds", 18), part("Apps", 14), part("Everything else", 0)),
        )
    }

    /** `form::ask`: what this save would delete. */
    private fun ask(form: ServerSettingsForm): ServerSettingsAsk? {
        val history = shortens(days(saved.messageDays), days(form.messageDays))
        val images = shortens(days(saved.imageDays), days(form.imageDays))
        val files = shortens(days(saved.fileDays), days(form.fileDays))
        val limit = form.mediaMb.trim().toLong()
        val lowered = limit < saved.mediaMb.trim().toLong()
        val over = StorageOver("$limit MB", "${minOf(usedMb() - limit, imagesMb + filesMb)} MB", form.deleteOldest)
            .takeIf { limit < usedMb() && (lowered || (form.deleteOldest && !saved.deleteOldest)) }
        if (history == null && images == null && files == null && over == null) return null
        return ServerSettingsAsk(
            title = if (over != null) "${over.limit} is less than what's stored" else "Delete what is already stored?",
            help = if (over != null) "This server is using ${usedMb()} MB, which is ${usedMb() - limit} MB over the new limit." else "The new limits apply to every guild, including what is already stored.",
            historyDays = history, imageDays = images, fileDays = files, over = over,
        )
    }

    /** Half of each kind for every age, so there is something to see go. */
    fun cleanup(imageDays: Int?, fileDays: Int?, delete: Boolean) {
        if (!shown()) return
        cleaned = null
        bump()
        scope.launch {
            delay(FETCH)
            val images = if (imageDays == null) 0 else imagesMb / 2
            val files = if (fileDays == null) 0 else filesMb / 2
            val used = usedMb()
            val outcome = { mb: Long -> CleanupOutcome("$mb MB", "${used - mb} MB") }
            if (delete) {
                imagesMb -= images
                filesMb -= files
            }
            cleaned = StorageCleanup(
                imageDays, fileDays, images.toInt(), files.toInt(), "$images MB", "$files MB",
                outcome(images), outcome(files), outcome(images + files), done = delete,
            )
            bump()
        }
    }

    fun save(form: ServerSettingsForm, confirmed: Boolean, free: Boolean): Result<Unit> {
        if (!shown()) return Result.failure(CoreError(FakeAgents.NOT_OPERATOR))
        if (!loaded) return Result.failure(CoreError(NOT_LOADED))
        val problem = parse(form)
        if (problem != null) return Result.failure(CoreError(problem))
        val asked = ask(form)
        if (!confirmed && asked != null) return Result.failure(CoreError("That deletes what is already stored. Confirm to save."))
        val limit = form.mediaMb.trim().toLong()
        if (asked?.over != null && (free || form.deleteOldest)) imagesMb = maxOf(0, limit - filesMb - OTHER_MB)
        saved = form.copy(name = form.name.trim(), description = form.description.trim(), lat = form.lat.trim(), lon = form.lon.trim())
        bump()
        return Result.success(Unit)
    }

    fun setPolicy(next: AppsPolicy) {
        if (!shown()) return
        policy = next
        bump()
    }

    fun setApproved(key: String, on: Boolean): Result<Unit> {
        if (!shown()) return Result.failure(CoreError(FakeAgents.NOT_OPERATOR))
        val hex = pubkeyFromInput(key).getOrElse { return Result.failure(CoreError(it.message.orEmpty())) }
        approved.remove(hex)
        if (on) approved += hex
        bump()
        return Result.success(Unit)
    }

    fun setBanned(key: String, on: Boolean): Result<Unit> {
        if (!shown()) return Result.failure(CoreError(FakeAgents.NOT_OPERATOR))
        val hex = pubkeyFromInput(key).getOrElse { return Result.failure(CoreError(it.message.orEmpty())) }
        banned.remove(hex)
        if (on) {
            banned += hex
            apps.removeEverywhere(hex)
        }
        bump()
        return Result.success(Unit)
    }

    /** `Form::parse`'s refusals: only what is not a number, the server checking the rest. */
    private fun parse(form: ServerSettingsForm): String? {
        val numbers = listOf(
            form.mediaMb to "Storage limit",
            form.uploadKb to "Chat pictures and files",
            form.avatarKb to "Guild icons, banners and event covers",
            form.stickerKb to "Stickers",
            form.fileDays to "Chat files",
            form.maxGuilds to "Guilds per person",
        )
        if (form.lat.isBlank() != form.lon.isBlank() || listOf(form.lat, form.lon).any { it.isNotBlank() && it.trim().toDoubleOrNull() == null }) {
            return "A location is a latitude and a longitude, or both left blank."
        }
        numbers.firstOrNull { it.first.trim().toLongOrNull()?.takeIf { n -> n >= 0 } == null }?.let { return "${it.second} must be a whole number." }
        if (form.messageDays.isNotBlank() && form.messageDays.trim().toIntOrNull() == null) return "Messages must be a whole number."
        if (form.imageDays.isNotBlank() && form.imageDays.trim().toIntOrNull() == null) return "Chat pictures must be a whole number."
        if (form.maxTotalGuilds.isNotBlank() && form.maxTotalGuilds.trim().toIntOrNull() == null) return "Guilds on this server must be a whole number."
        return null
    }

    companion object {
        const val FETCH = 500L
        const val OTHER_MB = 54L
        const val NOT_LOADED = "The server has not sent its settings yet."

        val SAMPLE = ServerSettingsForm(
            name = "purple-fox-42",
            description = "Game nights and book talk",
            listedPublic = true,
            lat = "52.5",
            lon = "13.4",
            mediaMb = "2048",
            uploadKb = "10000",
            avatarKb = "2000",
            stickerKb = "2000",
            fileDays = "30",
            imageDays = "",
            messageDays = "365",
            deleteOldest = false,
            maxGuilds = "5",
            maxTotalGuilds = "",
            operatorsOnly = false,
        )

        private fun days(text: String): Int? = text.trim().takeIf { it.isNotEmpty() }?.toInt()

        /** `form::shortens`: fewer days delete what more kept. */
        fun shortens(before: Int?, after: Int?): Int? = when {
            after == null -> null
            before == null -> after
            after < before -> after
            else -> null
        }
    }
}
