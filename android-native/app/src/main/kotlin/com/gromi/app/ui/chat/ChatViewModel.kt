package com.gromi.app.ui.chat

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.gromi.app.core.Core
import com.gromi.app.core.DocumentPicks
import com.gromi.app.core.Platform
import com.gromi.app.model.AttachmentDraft
import com.gromi.app.model.ChatWindow
import com.gromi.app.model.CroppedImage
import com.gromi.app.model.CustomEmoji
import com.gromi.app.model.FileRef
import com.gromi.app.model.Gif
import com.gromi.app.model.MessageRow
import com.gromi.app.model.Sticker
import com.gromi.app.model.StickerShelf
import java.io.File
import java.util.Locale
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** `state::ReplyDraft`: the name is a fallback, resolved again from the window while the row is held (trap 8). */
data class ReplyDraft(
    val channelId: String,
    val messageId: String,
    val authorPubkey: String,
    val authorName: String,
    val excerpt: String,
)

data class EditDraft(val channelId: String, val messageId: String, val text: String)

/** The composer's popovers: opening one closes the others, as `show_emoji`/`show_gif`/`show_stickers`/`show_attach` do. */
enum class ComposerPanel { Attach, Emoji, Gifs, Stickers }

/**
 * The chat page's own state: the draft, the reply and edit targets, which survive process death,
 * and where each conversation was left, which lasts the session as `SCROLL_JS` keeps it.
 */
class ChatViewModel(
    private val core: Core,
    private val platform: Platform,
    private val saved: SavedStateHandle,
) : ViewModel() {

    val window: StateFlow<ChatWindow?> = core.chat
    val recentEmoji: StateFlow<List<String>> = core.recentEmoji
    val stickers: StateFlow<StickerShelf> = core.stickers

    /** The composer is one per channel (`Composer` is keyed by it), so its draft is too. */
    var draft by mutableStateOf(
        TextFieldValue(
            saved.get<String>(DRAFT) ?: "",
            TextRange(saved.get<Int>(DRAFT_START) ?: 0, saved.get<Int>(DRAFT_END) ?: 0),
        ),
    )
        private set
    private var draftChannel: String? = saved.get<String>(DRAFT_CHANNEL)

    var reply by mutableStateOf(restoreReply())
        private set
    var editing by mutableStateOf(restoreEdit())
        private set

    /** The toast `submit` raises when the draft is kept. */
    var sendError by mutableStateOf<String?>(null)
        private set

    /** Raised by a swipe: the composer takes focus, which opens the keyboard. */
    var focusRequests by mutableIntStateOf(0)
        private set

    /** Raised by a send: `follow_bottom`, whoever sends is taken to the bottom to see it. */
    var followRequests by mutableIntStateOf(0)
        private set

    var panel by mutableStateOf(saved.get<String>(PANEL)?.let { name -> ComposerPanel.entries.firstOrNull { it.name == name } })
        private set

    /** The message the reaction picker is open on. */
    var reacting by mutableStateOf(saved.get<String>(REACTING))
        private set

    var attach by mutableStateOf(restoreAttach())
        private set
    private var attachJob: Job? = null

    /** The New sticker sheet; null while it is closed. */
    var newSticker by mutableStateOf(restoreSticker())
        private set
    private var stickerJob: Job? = null

    /** The name of the sticker just made, which the picker opens on. */
    var madeSticker by mutableStateOf<String?>(null)
        private set

    /** The sticker whose delete is being asked about. */
    var deletingSticker by mutableStateOf<Sticker?>(null)
        private set

    /** A picked picture in the crop editor, or the sheet's own being cropped again. */
    var stickerCrop by mutableStateOf(restoreCrop())
        private set

    /** Each file card's download, by its sentinel. */
    val downloads = mutableStateMapOf<String, Download>()

    /** View-once pictures being opened: one open at a time each. */
    var viewOnce by mutableStateOf(ViewOnceOpen())
        private set

    private val anchors = HashMap<String, ScrollAnchor>()
    private var lastTyping: Long? = null
    private var sending = false

    /** A conversation opened: the last one's composer and editor went with it. */
    fun open(channelId: String) {
        if (draftChannel == channelId) return
        draftChannel = channelId
        saved[DRAFT_CHANNEL] = channelId
        storeDraft(TextFieldValue())
        sendError = null
        lastTyping = null
        if (editing?.channelId != channelId) storeEdit(null)
        attachJob?.cancel()
        storeAttach(AttachState(generation = attach.generation + 1))
        showPanel(null)
        storeReacting(null)
    }

    fun onDraftChange(channelId: String, value: TextFieldValue, chipCodes: Set<String>) {
        val next = deleteWholeChip(draft, value, chipCodes)
        val changed = next.text != draft.text
        storeDraft(next)
        if (changed) sendError = null
        if (changed && next.text.isNotEmpty()) {
            val now = System.currentTimeMillis()
            if (shouldSendTyping(lastTyping, now)) {
                lastTyping = now
                core.setTyping(channelId)
            }
        }
    }

    // One send at a time: a second tap while the core answers would send the draft twice.
    fun submit(channelId: String) {
        if (attach.reading) return
        val text = draft.text.trim()
        if (attach.drafts.isNotEmpty()) {
            sendAttachments(channelId, text, attach.drafts)
            return
        }
        if (text.isEmpty() || sending) return
        val replyTo = reply?.takeIf { it.channelId == channelId }
        sending = true
        viewModelScope.launch {
            try {
                core.send(channelId, text, replyTo?.messageId)
                    .onSuccess {
                        if (draft.text.trim() == text) storeDraft(TextFieldValue())
                        if (replyTo != null && reply == replyTo) storeReply(null)
                        followRequests++
                    }
                    .onFailure { sendError = it.message ?: it.toString() }
            } finally {
                sending = false
            }
        }
    }

    fun pick(suggestion: Suggestion) {
        storeDraft(insertAt(draft, pickText(suggestion, space = true), replaceToken = true))
        recentKey(suggestion)?.let(core::noteEmojiUsed)
    }

    /** `ComposerEmojiPicker`: at the caret, no space after, and the picker closes. */
    fun pickEmoji(pick: Suggestion) {
        storeDraft(insertAt(draft, pickText(pick, space = false), replaceToken = false))
        recentKey(pick)?.let(core::noteEmojiUsed)
        showPanel(null)
    }

    fun togglePanel(next: ComposerPanel) = showPanel(if (panel == next) null else next)

    fun showPanel(next: ComposerPanel?) {
        panel = next
        saved[PANEL] = next?.name
        madeSticker = null
        if (next == ComposerPanel.Stickers) core.refreshStickers()
    }

    fun openReactions(row: MessageRow) = storeReacting(row.id)

    fun closeReactions() = storeReacting(null)

    private fun storeReacting(messageId: String?) {
        reacting = messageId
        saved[REACTING] = messageId
    }

    /** Offered only for an emoji that names its guild (`EmojiMenuTarget::guild_id`). */
    suspend fun saveEmoji(emoji: CustomEmoji, shortcode: String): Result<Unit> = core.saveEmoji(shortcode, emoji.media, emoji.guildId.orEmpty())

    fun removeSavedEmoji(emoji: CustomEmoji) = core.removeSavedEmoji(emoji.media)

    suspend fun searchGifs(query: String): Result<List<Gif>> = core.searchGifs(query)

    /** `send_gif`: on its own, so a half-written draft stays where it is. */
    fun sendGif(channelId: String, gif: Gif) {
        showPanel(null)
        val replyTo = reply?.takeIf { it.channelId == channelId }
        viewModelScope.launch {
            core.sendGif(channelId, gif.id, replyTo?.messageId)
                .onSuccess {
                    if (replyTo != null && reply == replyTo) storeReply(null)
                    followRequests++
                }
                .onFailure { sendError = it.message ?: it.toString() }
        }
    }

    fun sendSticker(channelId: String, sticker: Sticker) {
        core.sendSticker(channelId, sticker.id)
        showPanel(null)
    }

    fun askDeleteSticker(sticker: Sticker?) {
        deletingSticker = sticker
    }

    fun deleteSticker(sticker: Sticker) {
        deletingSticker = null
        stickers.value.guildId?.let { core.deleteSticker(it, sticker.id) }
    }

    /** `:name:`, as the desktop's Copy name. */
    fun copyStickerName(sticker: Sticker) = platform.copyText(":${sticker.shortcode}:")

    fun openNewSticker() {
        val guildId = stickers.value.guildId ?: return
        showPanel(null)
        storeSticker(StickerDraft(guildId))
    }

    fun closeNewSticker() {
        stickerJob?.cancel()
        leaveNewSticker(made = null)
    }

    /** Back to the picker that opened it, as `NewStickerDialog` does. */
    private fun leaveNewSticker(made: String?) {
        newSticker?.let { setOfNotNull(it.path, it.source).forEach(::discardCopy) }
        storeSticker(null)
        showPanel(ComposerPanel.Stickers)
        madeSticker = made
    }

    fun nameSticker(name: String) = changeSticker { it.copy(name = name, refused = null) }

    /** `STORED_IMAGE_EXTENSIONS`, then the crop editor, which checks the input limit as it decodes. */
    fun pickStickerImage() {
        viewModelScope.launch {
            val path = runCatching { platform.pickDocument(STORED_IMAGE_EXTENSIONS) }
                .getOrElse { error ->
                    if (error is CancellationException) throw error
                    changeSticker { it.copy(unreadable = error.message) }
                    return@launch
                } ?: return@launch
            if (newSticker == null) {
                discardCopy(path)
                return@launch
            }
            val bytes = withContext(Dispatchers.IO) { File(path).length() }
            changeSticker { it.copy(unreadable = null) }
            stickerCropCancelled()
            storeCrop(StickerCrop(path, bytes, stickers.value.maxBytes))
        }
    }

    /** Crop, on a picture already placed: the editor starts from the whole of it again. */
    fun recropSticker() {
        val draft = newSticker ?: return
        val source = draft.source ?: return
        storeCrop(StickerCrop(source, draft.sourceBytes, stickers.value.maxBytes))
    }

    /** `on_apply`: a crop still over the limit is kept, and the sheet says by how much. */
    fun stickerCropped(image: CroppedImage) = placeSticker(image.path, image.bytes)

    /** `on_original`: the picture already fits, so the picked copy itself is the sticker. */
    fun stickerOriginal() {
        stickerCrop?.let { placeSticker(it.path, it.bytes) }
    }

    private fun placeSticker(path: String, bytes: Long) {
        val crop = stickerCrop ?: return
        storeCrop(null)
        newSticker?.source?.takeIf { it != crop.path }?.let(::discardCopy)
        changeSticker { it.copy(path = path, bytes = bytes, source = crop.path, sourceBytes = crop.bytes, refused = null) }
    }

    fun stickerCropCancelled() {
        // Crop opens on the sheet's own source, which Cancel must leave for the next Crop.
        stickerCrop?.path?.takeIf { it != newSticker?.source }?.let(::discardCopy)
        storeCrop(null)
    }

    private fun storeCrop(next: StickerCrop?) {
        stickerCrop = next
        saved[STICKER_CROP] = next?.let { arrayListOf(it.path, it.bytes.toString(), it.limit.toString()) }
    }

    private fun restoreCrop(): StickerCrop? {
        val fields = saved.get<ArrayList<String>>(STICKER_CROP)?.takeIf { it.size == 3 } ?: return null
        return StickerCrop(fields[0], fields[1].toLongOrNull() ?: return null, fields[2].toLongOrNull() ?: return null)
    }

    /** The core only sends it: the sheet waits for the guild's stickers to hold it, or for the refusal. */
    fun createSticker() {
        val draft = newSticker ?: return
        val path = draft.path ?: return
        if (draft.adding || draft.name.isBlank()) return
        val code = draft.name.trim().lowercase(Locale.ROOT)
        val taken = stickers.value.stickers.any { it.shortcode == code }
        val before = core.errorToast.value
        storeSticker(draft.copy(adding = true, refused = null))
        stickerJob = viewModelScope.launch {
            val failed = core.createSticker(draft.guildId, draft.name, path).exceptionOrNull()
            if (failed != null) {
                changeSticker { it.copy(adding = false, refused = failed.message ?: failed.toString()) }
                return@launch
            }
            val answer = withTimeoutOrNull(STICKER_PATIENCE_MILLIS) {
                combine(stickers, core.errorToast) { shelf, error -> stickerAnswer(shelf, code, taken, error, before) }.filterNotNull().first()
            }
            when (answer) {
                StickerAnswer.Made -> leaveNewSticker(made = code)
                is StickerAnswer.Refused -> {
                    core.dismissToast()
                    changeSticker { it.copy(adding = false, refused = answer.why) }
                }
                null -> changeSticker { it.copy(adding = false, refused = NO_ANSWER) }
            }
        }
    }

    private fun changeSticker(change: (StickerDraft) -> StickerDraft) {
        newSticker?.let { storeSticker(change(it)) }
    }

    private fun storeSticker(next: StickerDraft?) {
        newSticker = next
        saved[STICKER] = next?.let {
            arrayListOf(it.guildId, it.name, it.path.orEmpty(), it.bytes.toString(), it.source.orEmpty(), it.sourceBytes.toString())
        }
    }

    private fun restoreSticker(): StickerDraft? {
        val fields = saved.get<ArrayList<String>>(STICKER)?.takeIf { it.size == 6 } ?: return null
        return StickerDraft(
            guildId = fields[0],
            name = fields[1],
            path = fields[2].ifEmpty { null },
            bytes = fields[3].toLongOrNull() ?: 0,
            source = fields[4].ifEmpty { null },
            sourceBytes = fields[5].toLongOrNull() ?: 0,
        )
    }

    /** The Image item: a picture, read and checked by the core before it is held. */
    fun takePhoto(channelId: String) = pickAttachment(channelId, image = true) {
        DocumentPicks(listOfNotNull(platform.takePhoto()), leftOut = false)
    }

    fun pickImage(channelId: String) = pickAttachment(channelId, image = true) {
        platform.pickDocuments(IMAGE_EXTENSIONS, it)
    }

    fun pickFile(channelId: String) = pickAttachment(channelId, image = false) {
        platform.pickDocuments(emptyList(), it)
    }

    var liveTransfer by mutableStateOf(false)
        private set
    private var directTransferJob: Job? = null
    private val completedDirectFiles = mutableStateOf(setOf<String>())

    fun directFileComplete(messageId: String): Boolean = messageId in completedDirectFiles.value

    fun cancelDirectFile() {
        directTransferJob?.cancel()
    }

    fun sendDirectFile(channelId: String) {
        showPanel(null)
        directTransfer { core.sendDirectFile(channelId) }
    }

    fun acceptDirectFile(row: MessageRow) {
        val name = row.directFileName ?: return
        if (directFileComplete(row.id)) return
        directTransfer {
            core.receiveDirectFile(row.id, name).onSuccess { saved ->
                if (saved) completedDirectFiles.value += row.id
            }
        }
    }

    private fun directTransfer(work: suspend () -> Result<Boolean>) {
        if (liveTransfer) return
        storeAttach(attach.clearError())
        liveTransfer = true
        directTransferJob = viewModelScope.launch {
            try {
                work().onFailure { storeAttach(attach.copy(error = it.message)) }
            } finally {
                liveTransfer = false
            }
        }
    }

    private fun pickAttachment(channelId: String, image: Boolean, pick: suspend (Int) -> DocumentPicks) {
        showPanel(null)
        if (!attach.canRead) return
        val reading = attach.startReading()
        storeAttach(reading)
        viewModelScope.launch {
            val picks = runCatching { pick(reading.room) }
                .getOrElse { error ->
                    if (error is CancellationException) throw error
                    if (reading.generation == attach.generation) storeAttach(attach.copy(reading = false, error = error.message))
                    return@launch
                }
            read(reading, channelId, picks.paths.map { it to File(it).name }, image, picks.leftOut, picks.refusal)
        }
    }

    /** `PASTE_JS` → `load_attachment(None)`: a clipboard picture, bounded at 2 MiB by the platform. */
    fun pasteImage(channelId: String) {
        if (!attach.canRead) return
        val reading = attach.startReading()
        storeAttach(reading)
        viewModelScope.launch {
            val path = runCatching {
                withContext(Dispatchers.IO) {
                    val bytes = platform.readClipboardImage()
                    val folder = File(platform.cacheDir(), "paste-${UUID.randomUUID()}").apply { mkdirs() }
                    File(folder, "pasted").apply { writeBytes(bytes) }.absolutePath
                }
            }.getOrElse { error ->
                if (error is CancellationException) throw error
                if (reading.generation == attach.generation) storeAttach(attach.copy(reading = false, error = error.message))
                return@launch
            }
            read(reading, channelId, listOf(path to null), image = true)
        }
    }

    private suspend fun read(
        reading: AttachState,
        channelId: String,
        picks: List<Pair<String, String?>>,
        image: Boolean,
        leftOut: Boolean = false,
        refusal: String? = null,
    ) {
        val results = mutableListOf<Result<AttachmentDraft>>()
        if (refusal != null) results += Result.failure<AttachmentDraft>(IllegalArgumentException(refusal))
        for ((path, name) in picks) {
            if (reading.generation != attach.generation) break
            results += core.prepareAttachment(channelId, path, name, image)
        }
        val next = attach.read(reading.generation, results, leftOut)
        val kept = next.drafts.mapTo(HashSet()) { it.path }
        picks.filter { it.first !in kept }.forEach { discardCopy(it.first) }
        if (reading.generation == attach.generation) storeAttach(next)
    }

    fun removeAttachment(path: String) {
        if (!attach.canRemove) return
        storeAttach(attach.remove(path))
    }

    fun toggleViewOnce() = storeAttach(attach.toggleViewOnce())

    /**
     * Each attachment is its own message, in order, the text and the reply with the first; one taken
     * leaves the composer, and the first refusal stops the rest, which stay with the reason.
     */
    private fun sendAttachments(channelId: String, text: String, items: List<AttachmentDraft>) {
        if (attach.sending != null) return
        val replyTo = reply?.takeIf { it.channelId == channelId }
        val started = attach.startSending()
        storeAttach(started)
        attachJob = viewModelScope.launch {
            for ((index, item) in items.withIndex()) {
                storeAttach(attach.progress(index))
                val first = index == 0
                val result = core.sendAttachment(
                    channelId,
                    if (first) text else "",
                    replyTo?.messageId.takeIf { first },
                    item,
                    started.viewOnce,
                )
                if (started.generation != attach.generation) return@launch
                val error = result.exceptionOrNull()
                if (error != null) {
                    storeAttach(attach.failed(error.message ?: error.toString()))
                    return@launch
                }
                storeAttach(attach.sentOne(item.path))
                if (first) {
                    if (draft.text.trim() == text) storeDraft(TextFieldValue())
                    if (replyTo != null) storeReply(null)
                    followRequests++
                }
            }
            storeAttach(attach.finished())
        }
    }

    /** `FileAttachment`'s download: the blob, checked against its stated size, saved where the person picks. */
    fun download(file: FileRef) {
        if (downloads[file.media]?.busy == true) return
        downloads[file.media] = Download(busy = true, error = null)
        viewModelScope.launch {
            val error = try {
                val expired = file.expiresAtMillis?.let { it <= System.currentTimeMillis() } == true
                val dmId = file.media.takeIf { it.startsWith("dm-file:") }?.removePrefix("dm-file:")
                val bytes = when {
                    expired -> null
                    dmId != null -> core.dmImage(dmId, original = true)
                    else -> core.originalMedia(file.media)
                }
                val limit = if (dmId != null) 10 * 1024 * 1024 else MAX_GUILD_UPLOAD_BYTES
                when {
                    expired -> "File expired"
                    bytes == null -> "The file is unavailable or expired."
                    bytes.size.toLong() != file.bytes || bytes.size > limit -> "Invalid file size"
                    else -> {
                        platform.saveDocument(file.name, bytes)
                        null
                    }
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                error.message ?: error.toString()
            }
            downloads[file.media] = Download(busy = false, error = error)
        }
    }

    fun format(format: Format) = storeDraft(wrapSelection(draft, format))

    fun startReply(row: MessageRow) =
        storeReply(ReplyDraft(row.channelId, row.id, row.authorPubkey, row.authorName, row.replyExcerpt))

    /** Focuses inside the gesture, where Android still lets focus raise the keyboard. */
    fun swipeReply(row: MessageRow) {
        startReply(row)
        focusRequests++
    }

    fun cancelReply() = storeReply(null)

    fun startEdit(row: MessageRow) = storeEdit(EditDraft(row.channelId, row.id, row.content))

    fun onEditChange(text: String) {
        editing?.let { storeEdit(it.copy(text = text)) }
    }

    fun cancelEdit() = storeEdit(null)

    fun saveEdit(row: MessageRow) {
        val edit = editing?.takeIf { it.messageId == row.id } ?: return
        when (val outcome = editOutcome(edit.text, row.content, row.image != null || row.attachment != null)) {
            EditOutcome.Cancel -> storeEdit(null)
            EditOutcome.Keep -> Unit
            is EditOutcome.Save -> {
                core.edit(row.channelId, row.id, outcome.text)
                storeEdit(null)
            }
        }
    }

    fun toggleReaction(row: MessageRow, emoji: String) = core.react(row.channelId, row.id, emoji)

    /** `react_picked`: a pick from the strip or the picker also counts as a recent use. */
    fun reactPicked(row: MessageRow, emoji: String) {
        core.noteEmojiUsed(emoji)
        core.react(row.channelId, row.id, emoji)
    }

    fun delete(row: MessageRow) = core.delete(row.channelId, row.id)
    fun pin(row: MessageRow) = core.pin(row.channelId, row.id, !row.pinned)
    fun bookmark(row: MessageRow) = core.toggleBookmark(row.channelId, row.id)
    fun retry(row: MessageRow) = core.retry(row.id)
    suspend fun dmFailure(messageId: String) = core.dmFailure(messageId)
    suspend fun sendDmReport(messageId: String) = core.sendDmReport(messageId)
    fun watchDmImage(messageId: String, watching: Boolean) = core.watchDmImage(messageId, watching)
    fun retryDmImage(row: MessageRow) = core.retryDmImage(row.id)
    fun retryPreview(id: String) = core.retryDmImage(id)
    fun cancelDmImage(row: MessageRow) = core.cancelDmImage(row.id)

    /** The bytes go straight to [show]: once opened, the viewer holds the only copy. */
    fun openViewOnce(row: MessageRow, show: (ByteArray) -> Unit) {
        viewOnce = viewOnce.start(row.id) ?: return
        viewModelScope.launch {
            core.openViewOnce(row.channelId, row.id).onSuccess(show)
            viewOnce = viewOnce.finish(row.id)
        }
    }
    /** The original is older than the reply, so the reply's time bounds the search; the reply's channel is the open one. */
    fun jumpToQuoted(row: MessageRow) {
        row.reply?.let { core.jumpToMessage(row.channelId, it.messageId, row.createdAtMillis) }
    }

    fun messageJump(channelId: String) = core.messageJump(channelId)
    fun jumpDone() = core.jumpDone()
    fun vote(row: MessageRow, option: Int) = core.votePoll(row.id, option)
    fun endPoll(row: MessageRow) = core.endPoll(row.id)
    fun dismissNote(invocationId: String) = core.dismissCommandNote(invocationId)
    fun commandNotes(channelId: String) = core.commandNotes(channelId)
    fun copy(row: MessageRow) = platform.copyText(row.content)
    fun openLink(url: String) = platform.openExternal(url)
    fun loadOlder(channelId: String) = core.loadOlder(channelId)
    fun markRead(channelId: String) = core.markRead(channelId)
    fun setDmPaneOpen(open: Boolean) = core.setDmPaneOpen(open)

    fun mentionCandidates(channelId: String) = core.mentionCandidates(channelId)
    fun openProfile(pubkey: String) = core.openProfile(pubkey)
    fun unicodeEmoji() = core.unicodeEmoji()

    fun keep(channelId: String, anchor: ScrollAnchor?) {
        if (anchor == null) anchors.remove(channelId) else anchors[channelId] = anchor
    }

    fun kept(channelId: String): ScrollAnchor? = anchors[channelId]

    private fun storeDraft(value: TextFieldValue) {
        draft = value
        saved[DRAFT] = value.text
        saved[DRAFT_START] = value.selection.start
        saved[DRAFT_END] = value.selection.end
    }

    private fun storeReply(value: ReplyDraft?) {
        reply = value
        saved[REPLY] = value?.let { arrayListOf(it.channelId, it.messageId, it.authorPubkey, it.authorName, it.excerpt) }
    }

    private fun restoreReply(): ReplyDraft? =
        saved.get<ArrayList<String>>(REPLY)?.takeIf { it.size == 5 }?.let { ReplyDraft(it[0], it[1], it[2], it[3], it[4]) }

    /** A copy this app made for a pick or a paste, gone once nothing holds it (`pickDocument`: the caller deletes its folder). */
    private fun storeAttach(next: AttachState) {
        val old = attach.drafts.map { it.path }
        attach = next
        saved[ATTACH] = packAttachments(next)
        val held = next.drafts.mapTo(HashSet()) { it.path }
        old.filter { it !in held }.forEach(::discardCopy)
    }

    private fun restoreAttach(): AttachState = unpackAttachments(saved.get<ArrayList<String>>(ATTACH))

    private fun discardCopy(path: String) {
        val folder = File(path).parentFile ?: return
        if (!folder.name.startsWith("document-") && !folder.name.startsWith("paste-")) return
        viewModelScope.launch(Dispatchers.IO) { folder.deleteRecursively() }
    }

    private fun storeEdit(value: EditDraft?) {
        editing = value
        saved[EDIT] = value?.let { arrayListOf(it.channelId, it.messageId, it.text) }
    }

    private fun restoreEdit(): EditDraft? =
        saved.get<ArrayList<String>>(EDIT)?.takeIf { it.size == 3 }?.let { EditDraft(it[0], it[1], it[2]) }

    private companion object {
        const val PANEL = "panel"
        const val REACTING = "reacting"
        const val ATTACH = "attach"
        const val STICKER = "sticker"
        const val STICKER_CROP = "stickerCrop"

        /** `protocol::MAX_GUILD_UPLOAD_BYTES`. */
        const val MAX_GUILD_UPLOAD_BYTES = 10_000_000

        /** `stickers.rs` `PATIENCE`, and what the sheet says once it runs out. */
        const val STICKER_PATIENCE_MILLIS = 10_000L
        const val NO_ANSWER = "No answer from the server. Try again."
        const val DRAFT = "draft"
        const val DRAFT_START = "draftStart"
        const val DRAFT_END = "draftEnd"
        const val DRAFT_CHANNEL = "draftChannel"
        const val REPLY = "reply"
        const val EDIT = "edit"
    }
}
