package com.gromi.app.model

import androidx.compose.runtime.Immutable

// The FFI's server settings records, one to one; `UInt` is `Int`, `ULong` is `Long`.

enum class AppsPolicy { Open, Approved, Off }

/** Numbers kept as typed, so a half-written one does not jump; the core parses them. */
@Immutable
data class ServerSettingsForm(
    val name: String,
    val description: String,
    val listedPublic: Boolean,
    /** Latitude and longitude, both or neither. */
    val lat: String,
    val lon: String,
    val mediaMb: String,
    val uploadKb: String,
    val avatarKb: String,
    val stickerKb: String,
    val fileDays: String,
    /** Blank keeps chat pictures as long as their message. */
    val imageDays: String,
    /** Blank keeps it forever. */
    val messageDays: String,
    /** A full server deletes the oldest chat pictures and files instead of refusing new ones. */
    val deleteOldest: Boolean,
    val maxGuilds: String,
    /** Blank is no limit. */
    val maxTotalGuilds: String,
    val operatorsOnly: Boolean,
)

/** Set by the launch configuration: shown, not editable here. */
@Immutable
data class ServerSettingPins(
    val name: Boolean = false,
    val description: Boolean = false,
    val listedPublic: Boolean = false,
    val location: Boolean = false,
    val mediaMaxBytes: Boolean = false,
)

enum class StorageLevel { Ok, Near, Full }

/** [share] is of the bar, 0 to 1; the label is the core's, translated. */
@Immutable
data class StoragePart(val label: String, val size: String, val share: Float)

/** Sizes are the core's words: "469.3 MB", "2 GB". */
@Immutable
data class StorageOverview(val used: String, val limit: String, val percent: Int, val level: StorageLevel, val parts: List<StoragePart>)

/** What deleting would free, and what stays in use after. */
@Immutable
data class CleanupOutcome(val freed: String, val left: String)

/** What is older than the days asked, or once [done], what was deleted. */
@Immutable
data class StorageCleanup(
    val imageDays: Int?,
    val fileDays: Int?,
    val images: Int,
    val files: Int,
    val imageSize: String,
    val fileSize: String,
    val onlyImages: CleanupOutcome,
    val onlyFiles: CleanupOutcome,
    val both: CleanupOutcome,
    val done: Boolean,
)

/** A new limit under what is stored; [alwaysFrees] leaves nothing to choose. */
@Immutable
data class StorageOver(val limit: String, val frees: String, val alwaysFrees: Boolean)

/** What Save would delete, asked first. */
@Immutable
data class ServerSettingsAsk(
    val title: String,
    val help: String,
    val historyDays: Int?,
    val imageDays: Int?,
    val fileDays: Int?,
    val over: StorageOver?,
)

@Immutable
data class ServerSettingsChanges(val dirty: Boolean = false, val ask: ServerSettingsAsk? = null)

/** [agent]: its manifest says it is an AI agent, drawn as "AI" (trap 39: shown, never trusted). */
@Immutable
data class ServerAppRow(val guildName: String, val botPubkey: String, val name: String, val agent: Boolean)

/** [approved] and [banned] are hex keys. */
@Immutable
data class ServerAppsTab(
    val policy: AppsPolicy,
    val approved: List<String>,
    val banned: List<String>,
    val installs: List<ServerAppRow>,
)

/** [form] and [apps] are null until the server answers. */
@Immutable
data class ServerSettingsSnapshot(
    val form: ServerSettingsForm?,
    val pinned: ServerSettingPins,
    val pinHint: String,
    /** Registers on a rendezvous: otherwise the name only labels the server list. */
    val publishes: Boolean,
    val mediaMinMb: Long,
    val storage: StorageOverview?,
    val cleanup: StorageCleanup?,
    /** Null is the system guilds. */
    val defaultGuild: String?,
    val defaultChoices: List<GuildChoice>,
    /** The default's label when the picker does not list it. */
    val unlistedDefault: String?,
    /** That default is private: newcomers join no guild. */
    val privateDefault: Boolean,
    val apps: ServerAppsTab?,
)
