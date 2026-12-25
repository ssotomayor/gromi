package com.gromi.app.ui.server

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.gromi.app.core.Core
import com.gromi.app.model.AppsPolicy
import com.gromi.app.model.ServerSettingsChanges
import com.gromi.app.model.ServerSettingsForm
import com.gromi.app.model.ServerSettingsSnapshot
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Server Settings' form and section, kept across Activity recreation; one Save for every drafted section. */
class ServerSettingsViewModel(val core: Core, private val saved: SavedStateHandle) : ViewModel() {

    var open by mutableStateOf(saved.get<Boolean>(OPEN) == true)
        private set

    /** Null is the index. */
    var section by mutableStateOf(saved.get<String>(SECTION)?.let { name -> ServerSection.entries.firstOrNull { it.name == name } })
        private set
    var snapshot by mutableStateOf<ServerSettingsSnapshot?>(null)
        private set
    var form by mutableStateOf(saved.get<ArrayList<String>>(FORM)?.let(ServerFormCodec::decode))
        private set
    var changes by mutableStateOf(ServerSettingsChanges())
        private set

    /** What Save deletes is being asked, until Cancel or the answer. */
    var confirming by mutableStateOf(saved.get<Boolean>(CONFIRM) == true)
        private set

    /** "Free up space" is open. */
    var freeing by mutableStateOf(false)
        private set
    var deleting by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    var approveInput by mutableStateOf(saved.get<String>(APPROVE).orEmpty())
        private set
    var banInput by mutableStateOf(saved.get<String>(BAN).orEmpty())
        private set

    private var held: ServerSettingsForm? = null
    private var watcher: Job? = null
    private var changesJob: Job? = null

    fun show() {
        storeOpen(true)
        showSection(null)
        storeForm(null)
        storeConfirm(false)
        error = null
        held = null
    }

    fun attach() {
        if (watcher != null) return
        core.openServerSettings()
        watcher = viewModelScope.launch {
            core.serverSettings.collect { next ->
                snapshot = next
                if (deleting && next?.cleanup?.done == true) cancelFreeSpace()
                val savedForm = next?.form
                val adopted = adoptSaved(held, savedForm, form)
                if (savedForm != null) held = savedForm
                if (adopted != form) storeForm(adopted) else refreshChanges()
            }
        }
    }

    fun close() {
        watcher?.cancel()
        watcher = null
        storeOpen(false)
        storeForm(null)
        storeConfirm(false)
        cancelFreeSpace()
        storeApprove("")
        storeBan("")
        held = null
        snapshot = null
    }

    fun showSection(next: ServerSection?) {
        section = next
        saved[SECTION] = next?.name
    }

    fun edit(change: (ServerSettingsForm) -> ServerSettingsForm) {
        form?.let { storeForm(change(it)) }
    }

    fun discard() {
        error = null
        storeForm(held)
    }

    fun save() {
        if (changes.ask != null) storeConfirm(true) else send(confirmed = false, free = false)
    }

    fun cancelConfirm() = storeConfirm(false)

    fun confirmSave(free: Boolean) = send(confirmed = true, free = free)

    fun askFreeSpace() {
        freeing = true
    }

    fun cancelFreeSpace() {
        freeing = false
        deleting = false
    }

    fun previewCleanup(imageDays: Int?, fileDays: Int?) = core.previewStorageCleanup(imageDays, fileDays)

    fun freeStorage(imageDays: Int?, fileDays: Int?) {
        if (deleting) return
        deleting = true
        core.freeStorage(imageDays, fileDays)
        viewModelScope.launch {
            delay(DELETE_PATIENCE)
            deleting = false
        }
    }

    private fun send(confirmed: Boolean, free: Boolean) {
        val current = form ?: return
        viewModelScope.launch {
            core.saveServerSettings(current, confirmed, free)
                .onSuccess {
                    error = null
                    storeConfirm(false)
                }
                .onFailure { failure ->
                    if (!confirmed && changes.ask != null) {
                        storeConfirm(true)
                    } else {
                        storeConfirm(false)
                        error = failure.message
                    }
                }
        }
    }

    fun setDefaultGuild(guildId: String?) = core.setDefaultGuild(guildId)

    fun choosePolicy(policy: AppsPolicy) = core.setAppsPolicy(policy)

    fun typeApprove(text: String) = storeApprove(text)

    fun typeBan(text: String) = storeBan(text)

    fun approve(key: String, on: Boolean) {
        viewModelScope.launch { core.setAppApproved(key, on).onSuccess { if (on) storeApprove("") } }
    }

    fun ban(key: String, on: Boolean) {
        viewModelScope.launch { core.setAppBanned(key, on).onSuccess { if (on && key == banInput) storeBan("") } }
    }

    private fun refreshChanges() {
        val current = form ?: return
        changesJob?.cancel()
        changesJob = viewModelScope.launch { core.serverSettingsChanges(current).onSuccess { changes = it } }
    }

    private fun storeOpen(on: Boolean) {
        open = on
        saved[OPEN] = on
    }

    private fun storeForm(next: ServerSettingsForm?) {
        form = next
        saved[FORM] = next?.let(ServerFormCodec::encode)
        if (next == null) changes = ServerSettingsChanges() else refreshChanges()
    }

    private fun storeConfirm(on: Boolean) {
        confirming = on
        saved[CONFIRM] = on
    }

    private fun storeApprove(text: String) {
        approveInput = text
        saved[APPROVE] = text
    }

    private fun storeBan(text: String) {
        banInput = text
        saved[BAN] = text
    }

    private companion object {
        const val OPEN = "serverSettings.open"
        const val SECTION = "serverSettings.section"
        const val FORM = "serverSettings.form"
        const val CONFIRM = "serverSettings.confirm"
        const val APPROVE = "serverSettings.approve"
        const val BAN = "serverSettings.ban"
        const val DELETE_PATIENCE = 8_000L
    }
}
