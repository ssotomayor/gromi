package com.gromi.app.ui.chat

import android.graphics.BitmapFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.gromi.app.core.Core
import com.gromi.app.i18n.LocalI18n
import com.gromi.app.i18n.t
import com.gromi.app.media.PictureSource
import com.gromi.app.model.MyAccount
import com.gromi.app.nav.BackEntry
import com.gromi.app.nav.BackPriority
import com.gromi.app.theme.Gromi
import com.gromi.app.theme.MonoFamily
import com.gromi.app.theme.colorMix
import com.gromi.app.ui.components.Avatar
import com.gromi.app.ui.components.BottomSheet
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.DxTextField
import com.gromi.app.ui.components.ModalButton
import com.gromi.app.ui.components.ModalCard
import com.gromi.app.ui.components.ModalFooter
import com.gromi.app.ui.components.ModalHeading
import com.gromi.app.ui.components.Picture
import com.gromi.app.ui.components.PrimaryButton
import com.gromi.app.ui.components.SectionLabel
import com.gromi.app.ui.components.ToneButton
import com.gromi.app.ui.components.dashedBorder
import java.time.ZoneId
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** `stickers.rs` `NAME_MAX`. */
private const val MAX_STICKER_NAME = 32

/** What the sticker picker opens over everything: New sticker, and the question before a delete. */
@Composable
fun StickerOverlays(vm: ChatViewModel, core: Core, guildName: String) {
    vm.newSticker?.let { draft ->
        val shelf by vm.stickers.collectAsStateWithLifecycle()
        if (shelf.guildId == draft.guildId && shelf.canManage) {
            val account by core.myAccount.collectAsStateWithLifecycle()
            val window by core.chat.collectAsStateWithLifecycle()
            val tint = window?.rows?.lastOrNull { it.authorPubkey == account?.pubkey }?.nameColor
            NewStickerSheet(vm, draft, shelf.maxBytes, guildName, account, tint?.let { Color(it) } ?: Gromi.colors.text)
        }
    }
    vm.deletingSticker?.let { sticker ->
        val keep = { vm.askDeleteSticker(null) }
        BackEntry(BackPriority.OVERLAY, onBack = keep)
        ModalCard(onDismiss = keep, maxWidth = 416.dp) {
            ModalHeading(t("Delete :{0}:?", sticker.shortcode), color = Gromi.colors.danger)
            Text(
                t("Nobody will be able to send it any more. Messages that used it keep the picture."),
                color = Gromi.colors.textMuted,
                fontSize = 14.sp,
                lineHeight = 20.sp,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            )
            ModalFooter {
                ModalButton(t("Cancel"), Gromi.colors.textMuted, outlined = false, onClick = keep)
                ModalButton(t("Delete"), Gromi.colors.danger, outlined = true) { vm.deleteSticker(sticker) }
            }
        }
    }
}

/** `NewSticker`: a picture, cropped and weighed against the server's limit, a name, and how it will look. */
@Composable
private fun NewStickerSheet(vm: ChatViewModel, draft: StickerDraft, limit: Long, guildName: String, me: MyAccount?, tint: Color) {
    val colors = Gromi.colors
    val i18n = LocalI18n.current
    val weight = draft.path?.let { stickerWeight(draft.bytes, limit) }
    val ready = weight != null && !weight.over && !draft.adding && draft.name.isNotBlank()
    val submit = { if (ready) vm.createSticker() }
    val focus = remember { FocusRequester() }
    LaunchedEffect(draft.path) { if (draft.path != null && draft.name.isBlank()) focus.requestFocus() }
    BottomSheet(onDismiss = vm::closeNewSticker, title = t("New sticker")) {
        Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
            Help(t("for {0}", guildName))
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (draft.path != null && weight != null) {
                    Placed(draft.path, weight, enabled = !draft.adding, onCrop = vm::recropSticker, onChange = vm::pickStickerImage)
                } else {
                    ChoosePicture(vm::pickStickerImage)
                }
                draft.unreadable?.let { Problem(i18n.message(it)) }
            }
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                val name = t("Name")
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(name, color = colors.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                    Text("${draft.name.length}/$MAX_STICKER_NAME", color = colors.textDim, fontFamily = MonoFamily, fontSize = 11.5.sp)
                }
                DxTextField(
                    value = draft.name,
                    onValueChange = { vm.nameSticker(it.take(MAX_STICKER_NAME)) },
                    placeholder = t("e.g. gromi_hola"),
                    modifier = Modifier.focusRequester(focus).semantics { contentDescription = name },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { submit() }),
                )
                val refused = draft.refused
                if (refused != null) Problem(i18n.message(refused)) else Help(t("Shown when someone hovers it, and used to find it in search."))
            }
            if (weight?.over == true) TooBig(weight)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SectionLabel(t("In chat"))
                InChat(draft.path, me, tint)
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Help(t("Everyone in this guild can send it."))
                PrimaryButton(
                    if (draft.adding) t("Adding…") else t("Add sticker"),
                    onClick = submit,
                    enabled = ready || draft.adding,
                    busy = draft.adding,
                    icon = DxIcons.Plus,
                )
            }
        }
    }
}

@Composable
private fun Help(text: String, modifier: Modifier = Modifier, align: TextAlign = TextAlign.Start) {
    Text(text, color = Gromi.colors.textDim, fontSize = 12.5.sp, lineHeight = 18.sp, textAlign = align, modifier = modifier)
}

@Composable
private fun Problem(text: String) {
    Text(
        text,
        color = Gromi.colors.danger,
        fontSize = 12.5.sp,
        lineHeight = 18.sp,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
}

/** `.dxf-stk-drop`, where a phone has nothing to drop. */
@Composable
private fun ChoosePicture(onPick: () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(18.dp)
    Column(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 180.dp)
            .clip(shape)
            .background(colors.panel)
            .dashedBorder(colors.borderStrong, 18.dp)
            .clickable(role = Role.Button, onClick = onPick)
            .padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterVertically),
    ) {
        Box(Modifier.size(52.dp).clip(RoundedCornerShape(15.dp)).background(colors.accentSoft), contentAlignment = Alignment.Center) {
            Icon(DxIcons.ImagePlus, contentDescription = null, tint = colors.accentStrong, modifier = Modifier.size(26.dp))
        }
        Text(t("Choose an image"), color = colors.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
    }
    Help(t("PNG, JPEG, GIF or WebP. You'll crop it to a square next."), Modifier.fillMaxWidth(), TextAlign.Center)
}

@Composable
private fun Placed(path: String, weight: StickerWeight, enabled: Boolean, onCrop: () -> Unit, onChange: () -> Unit) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(18.dp)
    Box(
        Modifier
            .fillMaxWidth()
            .height(200.dp)
            .clip(shape)
            .checkerboard(colors.panel2, colors.edge)
            .border(1.dp, if (weight.over) colors.danger else colors.edgeStrong, shape),
        contentAlignment = Alignment.Center,
    ) {
        Picture(PictureSource.Local(path), t("Your sticker"), Modifier.size(160.dp), contentScale = ContentScale.Fit)
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        ToneButton(t("Crop"), onCrop, Modifier.weight(1f), enabled = enabled, icon = DxIcons.Crop)
        ToneButton(t("Change"), onChange, Modifier.weight(1f), enabled = enabled, icon = DxIcons.Image)
    }
    Weight(path, weight)
}

/** `.dxf-stk-weight`: the picture's own size, and its bytes against the server's limit. */
@Composable
private fun Weight(path: String, weight: StickerWeight) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    val tint = if (weight.over) colors.danger else colors.success
    var size by remember(path) { mutableStateOf<Pair<Int, Int>?>(null) }
    LaunchedEffect(path) { size = withContext(Dispatchers.IO) { pictureSize(path) } }
    Column(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(colors.panel)
            .border(1.dp, colors.border, shape)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row {
            Text(size?.let { (w, h) -> "$w × $h" }.orEmpty(), color = colors.textMuted, fontSize = 12.sp, modifier = Modifier.weight(1f))
            Text(t("{0} KB / {1} KB", weight.usedKb.toString(), weight.limitKb.toString()), color = tint, fontFamily = MonoFamily, fontSize = 12.sp)
        }
        Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(colors.edge)) {
            Box(Modifier.fillMaxWidth(weight.fraction).height(6.dp).clip(RoundedCornerShape(3.dp)).background(tint))
        }
    }
}

private fun pictureSize(path: String): Pair<Int, Int>? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    return if (bounds.outWidth > 0 && bounds.outHeight > 0) bounds.outWidth to bounds.outHeight else null
}

@Composable
private fun TooBig(weight: StickerWeight) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(12.dp)
    Row(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(colorMix(colors.danger, 0.08f, Color.Transparent, 0f))
            .border(1.dp, colorMix(colors.danger, 0.35f, Color.Transparent, 0f), shape)
            .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }
            .padding(12.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(DxIcons.Alert, contentDescription = null, tint = colors.danger, modifier = Modifier.size(18.dp))
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                t("Too big for this server ({0} KB of {1} KB).", weight.usedKb.toString(), weight.limitKb.toString()),
                color = colors.text,
                fontSize = 13.sp,
                lineHeight = 19.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Text(t("Crop in closer, or choose a smaller picture."), color = colors.textMuted, fontSize = 13.sp, lineHeight = 19.sp)
        }
    }
}

/** `.dxf-stk-chat`: the sticker as a message from me, or the space it will take. */
@Composable
private fun InChat(path: String?, me: MyAccount?, tint: Color) {
    val colors = Gromi.colors
    val shape = RoundedCornerShape(14.dp)
    val name = me?.name.orEmpty()
    val clock = remember { clockTime(System.currentTimeMillis(), ZoneId.systemDefault()) }
    Row(
        Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(colors.panel)
            .border(1.dp, colors.border, shape)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Avatar(me?.avatar, name, size = 36.dp, key = me?.pubkey, corner = 10.dp)
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(name, color = tint, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Text(clock, color = colors.textDim, fontFamily = MonoFamily, fontSize = 11.sp)
            }
            if (path != null) {
                Picture(PictureSource.Local(path), null, Modifier.size(160.dp), contentScale = ContentScale.Fit)
            } else {
                Box(Modifier.size(110.dp).dashedBorder(colors.borderStrong, 14.dp))
            }
        }
    }
}
