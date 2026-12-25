package com.gromi.app.ui.server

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
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gromi.app.i18n.t
import com.gromi.app.model.ServerSettingsAsk
import com.gromi.app.model.ServerSettingsSnapshot
import com.gromi.app.nav.BackEntry
import com.gromi.app.nav.BackPriority
import com.gromi.app.theme.Gromi
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.GroupedList
import com.gromi.app.ui.components.ModalButton
import com.gromi.app.ui.components.ModalCard
import com.gromi.app.ui.components.ModalFooter
import com.gromi.app.ui.components.ModalHeading
import com.gromi.app.ui.components.RadioList
import com.gromi.app.ui.components.RadioOption
import com.gromi.app.ui.components.SectionLabel
import com.gromi.app.ui.components.SegmentedControl
import com.gromi.app.ui.components.SwitchRow
import com.gromi.app.ui.guild.PageNote

/** Free up space, and what a Save deletes: both over the whole sheet (trap 22). */
@Composable
internal fun StoragePrompts(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot) {
    val ask = vm.changes.ask
    when {
        vm.freeing -> FreeSpacePrompt(vm, snapshot)
        vm.confirming && ask != null -> SavePrompt(vm, snapshot, ask)
    }
}

@Composable
private fun PromptBody(content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) { content() }
}

@Composable
private fun Result(big: String, small: String) {
    Column {
        Text(big, color = Gromi.colors.text, fontSize = 22.sp, fontWeight = FontWeight.SemiBold)
        PageNote(small)
    }
}

@Composable
private fun FreeSpacePrompt(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot) {
    val colors = Gromi.colors
    var days by rememberSaveable { mutableIntStateOf(90) }
    var pictures by rememberSaveable { mutableStateOf(true) }
    var files by rememberSaveable { mutableStateOf(true) }
    BackEntry(BackPriority.SETTINGS, onBack = vm::cancelFreeSpace)
    LaunchedEffect(days) { vm.previewCleanup(days, days) }
    val found = snapshot.cleanup?.takeIf { !it.done && it.imageDays == days && it.fileDays == days }
    val outcome = found?.let { cleanupOutcome(it, pictures, files) }
    val counting = t("Counting…")
    ModalCard(onDismiss = vm::cancelFreeSpace, maxWidth = 440.dp) {
        ModalHeading(t("Free up space"), color = colors.text)
        Column(Modifier.weight(1f, fill = false)) {
            PromptBody {
                PageNote(t("Deletes from every guild on this server, right away."))
                SectionLabel(t("Older than"))
                SegmentedControl(
                    listOf(30 to t("30 days"), 90 to t("90 days"), 180 to t("6 months"), 365 to t("1 year")),
                    days,
                    { days = it },
                    Modifier.fillMaxWidth(),
                    fill = true,
                )
                GroupedList {
                    SwitchRow(
                        t("Chat pictures"),
                        pictures,
                        { pictures = it },
                        icon = DxIcons.Image,
                        subtitle = found?.let { t("{0} pictures, {1}", it.images.toString(), it.imageSize) } ?: counting,
                    )
                    SwitchRow(
                        t("Chat files"),
                        files,
                        { files = it },
                        icon = DxIcons.Paperclip,
                        subtitle = found?.let { t("{0} files, {1}", it.files.toString(), it.fileSize) } ?: counting,
                    )
                }
                if (outcome != null) Result(outcome.freed, t("freed, leaving {0} in use", outcome.left))
                PageNote(t("Message text stays, and pinned messages keep their pictures and files. This can't be undone."))
            }
        }
        ModalFooter {
            ModalButton(t("Cancel"), colors.textMuted, outlined = false, onClick = vm::cancelFreeSpace)
            if (vm.deleting) {
                ModalButton(t("Deleting…"), colors.textDim, outlined = true, onClick = {})
            } else if (outcome != null) {
                ModalButton(t("Delete {0}", outcome.freed), colors.danger, outlined = true) {
                    vm.freeStorage(days.takeIf { pictures }, days.takeIf { files })
                }
            }
        }
    }
}

@Composable
private fun SavePrompt(vm: ServerSettingsViewModel, snapshot: ServerSettingsSnapshot, ask: ServerSettingsAsk) {
    val colors = Gromi.colors
    var free by rememberSaveable { mutableStateOf(false) }
    BackEntry(BackPriority.SETTINGS, onBack = vm::cancelConfirm)
    val expires = ask.imageDays != null || ask.fileDays != null
    LaunchedEffect(ask.imageDays, ask.fileDays) { if (expires) vm.previewCleanup(ask.imageDays, ask.fileDays) }
    val found = snapshot.cleanup?.takeIf { !it.done && it.imageDays == ask.imageDays && it.fileDays == ask.fileDays }
    val over = ask.over
    val deletes = asksToDelete(ask, free)
    ModalCard(onDismiss = vm::cancelConfirm, maxWidth = 440.dp) {
        ModalHeading(ask.title, color = colors.text)
        Column(Modifier.weight(1f, fill = false)) {
            PromptBody {
                PageNote(ask.help)
                if (over != null && !over.alwaysFrees) {
                    RadioList(
                        listOf(
                            RadioOption(true, t("Free {0} now", over.frees), t("Deletes the oldest chat pictures and files first. This can't be undone.")),
                            RadioOption(false, t("Keep everything"), t("New pictures and files are refused until this server is under {0}.", over.limit)),
                        ),
                        free,
                        { free = it },
                    )
                }
                if (expires) {
                    when {
                        found == null -> PageNote(t("Counting…"))
                        found.images + found.files == 0 -> PageNote(t("No picture or file stored now is that old."))
                        else -> Result(found.both.freed, t("deleted now: {0} pictures and {1} files", found.images.toString(), found.files.toString()))
                    }
                }
                ask.historyDays?.let {
                    PageNote(t("Messages older than {0} days will be deleted in every guild. This can't be undone.", it.toString()), color = colors.danger)
                }
            }
        }
        ModalFooter {
            ModalButton(t("Cancel"), colors.textMuted, outlined = false, onClick = vm::cancelConfirm)
            if (!expires || found != null) {
                ModalButton(if (deletes) t("Delete and save") else t("Save limit"), if (deletes) colors.danger else colors.accent, outlined = true) {
                    vm.confirmSave(free)
                }
            }
        }
    }
}
