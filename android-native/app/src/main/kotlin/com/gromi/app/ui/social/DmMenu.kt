package com.gromi.app.ui.social

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.gromi.app.core.Core
import com.gromi.app.i18n.t
import com.gromi.app.nav.BackEntry
import com.gromi.app.nav.BackPriority
import com.gromi.app.theme.Gromi
import com.gromi.app.ui.components.PopupItem
import com.gromi.app.ui.components.PopupMenu
import com.gromi.app.ui.components.PopupNote
import com.gromi.app.ui.components.PopupSeparator

@Composable
fun DmMenu(core: Core, channelId: String, at: Offset, onClose: () -> Unit) {
    val dms by core.dms.collectAsStateWithLifecycle()
    val dm = dms.firstOrNull { it.channelId == channelId }
    if (dm == null) {
        LaunchedEffect(channelId) { onClose() }
        return
    }
    var confirming by remember(dm.peerPubkey) { mutableStateOf(false) }
    BackEntry(BackPriority.OVERLAY) { onClose() }
    PopupMenu(at, onDismiss = onClose) {
        PopupNote(dm.name, color = Gromi.colors.textMuted)
        PopupSeparator()
        if (confirming) {
            PopupNote(t("Delete this conversation on this machine. The relays keep their copy, and a new message reopens it."))
            PopupItem(t("Cancel"), onClick = onClose)
            PopupItem(t("Delete"), color = Gromi.colors.danger) {
                core.forgetDm(dm.peerPubkey)
                onClose()
            }
        } else {
            PopupItem(if (dm.muted) t("Unmute this conversation") else t("Mute this conversation")) {
                core.setDmMuted(channelId, !dm.muted)
                onClose()
            }
            PopupItem(t("Delete conversation"), color = Gromi.colors.danger) { confirming = true }
        }
    }
}
