package com.gromi.app.ui.chat

import com.gromi.app.model.Sticker
import com.gromi.app.model.StickerShelf

/** The New sticker sheet's fields. [source] is the picked picture, kept so Crop can start from it again. */
data class StickerDraft(
    val guildId: String,
    val name: String = "",
    val path: String? = null,
    val bytes: Long = 0,
    val source: String? = null,
    val sourceBytes: Long = 0,
    /** Why the last picked picture could not be used, then why the server said no; the core's English. */
    val unreadable: String? = null,
    val refused: String? = null,
    val adding: Boolean = false,
)

/** A picked sticker picture in the crop editor: its size and the guild's limit decide "Use as is". */
data class StickerCrop(val path: String, val bytes: Long, val limit: Long)

/** `Weight`: the size rounds up and the limit down, so a sticker one byte over never reads as fitting. */
data class StickerWeight(val usedKb: Long, val limitKb: Long, val fraction: Float, val over: Boolean)

fun stickerWeight(used: Long, limit: Long) = StickerWeight(
    usedKb = (used + 999) / 1000,
    limitKb = limit / 1000,
    fraction = if (limit > 0) (used.toFloat() / limit).coerceIn(0f, 1f) else 1f,
    over = used > limit,
)

/** `.dxf-stk-grid`: under its full 460 px, four names no longer fit. */
fun stickerColumns(widthDp: Float): Int = if (widthDp > 455f) 4 else 3

/** `matching`: the stickers whose name holds what was typed, colons and case aside. */
fun matchingStickers(all: List<Sticker>, query: String): List<Sticker> = all.filter { emojiMatches(query, it.shortcode) }

sealed interface StickerAnswer {
    data object Made : StickerAnswer
    data class Refused(val why: String) : StickerAnswer
}

/**
 * What the server said to a new sticker called [code], or null while it has not answered. Where the
 * name was [taken] already, finding it is no answer; nor is the toast that was up [before].
 */
fun stickerAnswer(shelf: StickerShelf, code: String, taken: Boolean, error: String?, before: String?): StickerAnswer? = when {
    !taken && shelf.stickers.any { it.shortcode == code } -> StickerAnswer.Made
    error != null && error != before -> StickerAnswer.Refused(error)
    else -> null
}
