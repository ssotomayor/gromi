package com.gromi.app.ui.social

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.gromi.app.i18n.t
import com.gromi.app.nav.BackEntry
import com.gromi.app.nav.BackPriority
import com.gromi.app.theme.Gromi
import com.gromi.app.ui.components.ButtonTone
import com.gromi.app.ui.components.CodeField
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.IconAction
import com.gromi.app.ui.components.ModalCard
import com.gromi.app.ui.components.ModalHeading
import com.gromi.app.ui.components.ToneButton
import com.gromi.app.ui.home.HomeViewModel
import com.gromi.app.ui.workspace.pubkeyFromInput
import kotlinx.coroutines.delay

// A bare hex secret looks exactly like a public key.
internal fun friendKey(text: String): String? {
    val npub = text.trim().removePrefix("nostr:")
    if (!npub.startsWith("npub1") || npub.length != 63) return null
    return pubkeyFromInput(npub).getOrNull()
}

@Composable
internal fun AddFriendDialog(home: HomeViewModel, onClose: () -> Unit) {
    val me by home.core.activeIdentity.collectAsStateWithLifecycle()
    val contacts by home.core.contacts.collectAsStateWithLifecycle()
    val colors = Gromi.colors
    val focus = LocalFocusManager.current
    var input by remember { mutableStateOf("") }
    var invalidPaste by remember { mutableStateOf(false) }
    var copied by remember { mutableStateOf(false) }
    var pending by remember(input) { mutableStateOf(false) }
    var retry by remember(input) { mutableStateOf(false) }
    val peer = remember(input) { friendKey(input) }
    val contact = contacts.firstOrNull { it.pubkey == peer }
    val self = peer != null && peer == me?.pubkey
    LaunchedEffect(pending, contact) {
        if (pending) {
            if (contact == null) delay(5000)
            retry = contact == null
            pending = false
        }
    }
    LaunchedEffect(copied) {
        if (copied) {
            delay(2000)
            copied = false
        }
    }
    BackEntry(BackPriority.OVERLAY) { onClose() }
    ModalCard(onDismiss = onClose, maxWidth = 400.dp) {
        ModalHeading(t("Add friend")) {
            IconAction(DxIcons.Close, t("Close"), onClose)
        }
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(t("Paste your friend's public key (npub). Your contact list is public."), color = colors.textMuted, fontSize = 14.sp)
            CodeField(
                input,
                {
                    input = it
                    invalidPaste = false
                },
                placeholder = "npub1…",
                label = t("Public key"),
                mono = true,
            ) {
                IconAction(DxIcons.Clipboard, t("Paste"), {
                    val text = home.clipboardText().orEmpty().trim()
                    invalidPaste = friendKey(text) == null
                    input = if (invalidPaste) "" else text
                })
            }
            when {
                invalidPaste || (input.isNotBlank() && peer == null) -> Text(t("Paste a valid npub."), color = colors.danger)
                self -> Text(t("This is your own public key."), color = colors.warn)
                contact != null -> Text(contact.name, color = colors.text)
            }
            ToneButton(
                when {
                    contact != null -> t("In contacts")
                    pending -> t("Adding…")
                    retry -> t("Try again")
                    else -> t("Add friend")
                },
                {
                    if (peer != null) {
                        focus.clearFocus()
                        pending = true
                        home.core.setContact(peer, true)
                    }
                },
                Modifier.fillMaxWidth(),
                tone = ButtonTone.Soft,
                enabled = me != null && peer != null && !self && contact == null && !pending,
                icon = if (contact == null) DxIcons.UserPlus else DxIcons.Check,
            )
            ToneButton(
                if (copied) t("Copied") else t("Copy my public key"),
                { me?.let { copied = home.copy(it.npub) } },
                Modifier.fillMaxWidth(),
                enabled = me != null,
                icon = if (copied) DxIcons.Check else DxIcons.Copy,
            )
        }
    }
}
