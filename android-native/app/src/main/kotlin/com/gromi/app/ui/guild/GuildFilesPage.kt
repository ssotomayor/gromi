package com.gromi.app.ui.guild

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.gromi.app.i18n.t
import com.gromi.app.model.TabInfo
import com.gromi.app.theme.Gromi
import com.gromi.app.theme.MonoFamily
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.GroupedList
import com.gromi.app.ui.components.GroupedRow
import com.gromi.app.ui.components.SectionLabel

/** Files & retention: the server's upload sizes and how long it keeps things, which only its operator sets. */
@Composable
internal fun FilesPage(vm: GuildSettingsViewModel, info: TabInfo, onBack: () -> Unit) {
    val limits = vm.fileLimits
    SectionPage(info.title, onBack, subtitle = info.blurb, bottom = { DraftSaveBar(vm) }) {
        if (limits != null) {
            val megabytes = t("MB")
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionLabel(t("Largest upload"))
                GroupedList(dividerInset = 47.dp) {
                    ValueRow(DxIcons.Image, t("Chat pictures and files"), mbText(limits.filesKb), megabytes)
                    ValueRow(DxIcons.User, t("Guild icons, banners and event covers"), mbText(limits.avatarsKb), megabytes)
                    ValueRow(DxIcons.Smile, t("Stickers"), mbText(limits.stickersKb), megabytes)
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionLabel(t("Keep for"))
                GroupedList(dividerInset = 47.dp) {
                    KeptRow(DxIcons.Image, t("Chat pictures"), limits.imageDays)
                    KeptRow(DxIcons.Paperclip, t("Chat files"), limits.days)
                    KeptRow(DxIcons.Chat, t("Messages"), limits.messageDays)
                }
                PageNote(t("Set by this server's operator, the same in every guild."))
            }
        }
    }
}

/** [days] null is kept forever. */
@Composable
private fun KeptRow(icon: ImageVector, title: String, days: Int?) =
    if (days == null) ValueRow(icon, title, t("forever"), null) else ValueRow(icon, title, days.toString(), t("days"))

/** One value, read only: its name, then the value and its unit. */
@Composable
private fun ValueRow(icon: ImageVector, title: String, value: String, unit: String?) {
    val colors = Gromi.colors
    GroupedRow(title = title, icon = icon, minHeight = 60.dp) {
        Row(
            Modifier.widthIn(min = 96.dp).padding(horizontal = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.End),
        ) {
            Text(value, color = colors.textMuted, fontFamily = MonoFamily, fontSize = 14.sp, fontWeight = FontWeight.Medium)
            if (unit != null) Text(unit, color = colors.textDim, fontFamily = MonoFamily, fontSize = 11.sp)
        }
    }
}
