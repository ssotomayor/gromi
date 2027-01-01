package com.gromi.app.ui.chat

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gromi.app.i18n.t
import com.gromi.app.model.DmFailure
import com.gromi.app.theme.Gromi
import com.gromi.app.theme.MonoFamily
import com.gromi.app.ui.components.BottomSheet
import com.gromi.app.ui.components.PrimaryButton
import kotlinx.coroutines.launch

private sealed interface ReportState {
    data object Idle : ReportState
    data object Busy : ReportState
    data object Sent : ReportState
    data class Refused(val why: String) : ReportState
}

/** Why a DM was not sent, and the report of it: shown whole, sent only on a press. */
@Composable
internal fun DmFailureSheet(messageId: String, vm: ChatViewModel, onClose: () -> Unit) {
    var failure by remember(messageId) { mutableStateOf<DmFailure?>(null) }
    LaunchedEffect(messageId) {
        failure = vm.dmFailure(messageId)
        if (failure == null) onClose()
    }
    val known = failure ?: return
    val colors = Gromi.colors
    val scope = rememberCoroutineScope()
    var sending by remember(messageId) { mutableStateOf<ReportState>(ReportState.Idle) }
    BottomSheet(onDismiss = onClose, title = t("Why it was not sent")) {
        Column(
            Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(known.summary, color = colors.textMuted, fontSize = 14.sp, lineHeight = 20.sp)
            known.clockHint?.let { Text(it, color = colors.warn, fontSize = 14.sp, lineHeight = 20.sp) }
            for (relay in known.relays) {
                Column {
                    Text(relay.relay, color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    Text(relay.said, color = colors.textMuted, fontSize = 13.sp, lineHeight = 18.sp)
                }
            }
            Text(
                t("You can send this report to the people who make Gromi. It holds only what is below: no message, no key and no contact."),
                color = colors.textDim,
                fontSize = 13.sp,
                lineHeight = 19.sp,
            )
            SelectionContainer {
                Text(known.report.joinToString("\n"), color = colors.textMuted, fontFamily = MonoFamily, fontSize = 11.sp, lineHeight = 16.sp)
            }
            when (val now = sending) {
                ReportState.Sent -> SelectionContainer {
                    Text(
                        t("Report sent. Its code is {0}: give it to whoever is helping you.", known.code),
                        color = colors.text,
                        fontSize = 14.sp,
                        lineHeight = 20.sp,
                    )
                }
                is ReportState.Refused -> Text(now.why, color = colors.danger, fontSize = 13.sp)
                ReportState.Idle, ReportState.Busy -> Unit
            }
            if (sending != ReportState.Sent) {
                PrimaryButton(
                    if (sending == ReportState.Busy) t("Sending…") else t("Send report"),
                    enabled = sending != ReportState.Busy,
                    onClick = {
                        sending = ReportState.Busy
                        scope.launch {
                            sending = vm.sendDmReport(messageId)
                                .fold({ ReportState.Sent }, { ReportState.Refused(it.message.orEmpty()) })
                        }
                    },
                )
            }
        }
    }
}
