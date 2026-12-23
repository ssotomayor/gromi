package com.gromi.app.ui.chat

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import com.gromi.app.i18n.t
import com.gromi.app.media.PictureSource
import com.gromi.app.model.Sticker
import com.gromi.app.model.StickerShelf
import com.gromi.app.theme.DisplayFamily
import com.gromi.app.theme.DisplayTracking
import com.gromi.app.theme.Gromi
import com.gromi.app.ui.components.DxIcons
import com.gromi.app.ui.components.DxTextField
import com.gromi.app.ui.components.GromiMark
import com.gromi.app.ui.components.IconAction
import com.gromi.app.ui.components.MarkKind
import com.gromi.app.ui.components.Picture
import com.gromi.app.ui.components.PrimaryButton
import com.gromi.app.ui.components.ToneButton
import com.gromi.app.ui.components.TouchTarget

/** What the picker asks of the page. */
class StickerActions(
    val onSend: (Sticker) -> Unit,
    val onCopyName: (Sticker) -> Unit,
    val onDelete: (Sticker) -> Unit,
    val onNew: () -> Unit,
)

/**
 * `StickerPanel`: search, a grid of named tiles, and for a manager New sticker and a long press for
 * the tile's ⋯ menu. As in the emoji picker the search is not focused on open. [made] is a sticker
 * just added, scrolled to and outlined.
 */
@Composable
fun StickerPicker(shelf: StickerShelf, guildName: String, made: String?, actions: StickerActions, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val colors = Gromi.colors
    val screen = LocalConfiguration.current
    val none = shelf.loaded && shelf.stickers.isEmpty()
    val width = min(if (none) 400.dp else 460.dp, (screen.screenWidthDp - 24).dp)
    Column(
        modifier
            .width(width)
            .heightIn(max = (screen.screenHeightDp * 0.7f).dp)
            .popoverFrame(colors.panelSolid, colors.edgeStrong, 18.dp),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(start = 16.dp, top = 4.dp, end = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                t("Stickers"),
                color = colors.text,
                fontFamily = DisplayFamily,
                letterSpacing = DisplayTracking,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.semantics { heading() },
            )
            Text(guildName, color = colors.textDim, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (shelf.canManage && !none) ToneButton(t("New sticker"), actions.onNew, icon = DxIcons.Plus, minHeight = 40.dp)
            IconAction(DxIcons.Close, t("Close stickers"), onClose)
        }
        if (none) NoStickers(shelf.canManage, actions.onNew) else Stickers(shelf, stickerColumns(width.value), made, actions)
    }
}

@Composable
private fun NoStickers(canManage: Boolean, onNew: () -> Unit) {
    val colors = Gromi.colors
    Column(
        Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 28.dp, end = 28.dp, top = 10.dp, bottom = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(110.dp).clip(RoundedCornerShape(30.dp)).checkerboard(colors.panel2, colors.edge), contentAlignment = Alignment.Center) {
            GromiMark(MarkKind.Full, Modifier.size(84.dp))
        }
        Text(
            t("No stickers here yet"),
            color = colors.text,
            fontFamily = DisplayFamily,
            letterSpacing = DisplayTracking,
            fontWeight = FontWeight.Bold,
            fontSize = 17.sp,
            textAlign = TextAlign.Center,
        )
        Note(t("Stickers are pictures sent on their own, bigger than emoji. Every guild has its own."))
        if (canManage) {
            PrimaryButton(t("Add the first sticker"), onClick = onNew, icon = DxIcons.Plus)
        } else {
            Note(t("Someone who can manage emoji and stickers can add them."))
        }
    }
}

@Composable
private fun Note(text: String, modifier: Modifier = Modifier) {
    Text(text, color = Gromi.colors.textDim, fontSize = 12.5.sp, lineHeight = 18.sp, textAlign = TextAlign.Center, modifier = modifier)
}

@Composable
private fun Stickers(shelf: StickerShelf, columns: Int, made: String?, actions: StickerActions) {
    val colors = Gromi.colors
    val label = t("Find a sticker")
    var query by rememberSaveable { mutableStateOf("") }
    val shown = remember(shelf.stickers, query) { matchingStickers(shelf.stickers, query) }
    val grid = rememberLazyGridState()
    LaunchedEffect(made) {
        val at = shown.indexOfFirst { it.shortcode == made }
        if (at >= 0) grid.scrollToItem(at)
    }
    Column(Modifier.fillMaxWidth()) {
        DxTextField(
            value = query,
            onValueChange = { query = it },
            placeholder = label,
            fontSize = 13f,
            modifier = Modifier.padding(horizontal = 12.dp).semantics { contentDescription = label },
        )
        Box(Modifier.weight(1f, fill = false).fillMaxWidth()) {
            when {
                !shelf.loaded -> Note(t("Loading…"), Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 28.dp))
                shown.isEmpty() -> Note(t("No sticker is called that."), Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 28.dp))
                else -> LazyVerticalGrid(
                    columns = GridCells.Fixed(columns),
                    state = grid,
                    contentPadding = PaddingValues(12.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(shown, key = { it.id }) { sticker -> StickerTile(sticker, shelf.canManage, sticker.shortcode == made, actions) }
                }
            }
        }
        if (shelf.canManage) {
            Note(
                t("Hold a sticker for more"),
                Modifier
                    .fillMaxWidth()
                    .drawBehind { drawRect(colors.border, size = Size(size.width, 1.dp.toPx())) }
                    .padding(horizontal = 16.dp, vertical = 10.dp),
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StickerTile(sticker: Sticker, canManage: Boolean, landed: Boolean, actions: StickerActions) {
    val colors = Gromi.colors
    val source = remember(sticker.media) { PictureSource.of(sticker.media) }
    val send = t("Send sticker {0}", sticker.shortcode)
    var menu by remember { mutableStateOf(false) }
    val lit = menu || landed
    val shape = RoundedCornerShape(14.dp)
    Box {
        Column(
            Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(if (lit) colors.panel2 else colors.panel)
                .border(1.dp, if (lit) colors.accentStrong else colors.border, shape)
                .combinedClickable(
                    role = Role.Button,
                    onLongClickLabel = if (canManage) t("More for {0}", sticker.shortcode) else null,
                    onLongClick = if (canManage) ({ menu = true }) else null,
                    onClick = { actions.onSend(sticker) },
                )
                .semantics { contentDescription = send }
                .padding(start = 6.dp, end = 6.dp, top = 10.dp, bottom = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Picture(source, null, Modifier.size(72.dp), contentScale = ContentScale.Fit)
            Text(
                sticker.shortcode,
                color = if (lit) colors.text else colors.textMuted,
                fontSize = 11.5.sp,
                lineHeight = 15.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, modifier = Modifier.background(colors.panelSolid).widthIn(min = 170.dp)) {
            MenuRow(DxIcons.Copy, t("Copy name"), colors.text) {
                menu = false
                actions.onCopyName(sticker)
            }
            MenuRow(DxIcons.Trash, t("Delete sticker"), colors.danger) {
                menu = false
                actions.onDelete(sticker)
            }
        }
    }
}

@Composable
private fun MenuRow(icon: ImageVector, label: String, color: Color, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(label, color = color, fontSize = 14.sp) },
        leadingIcon = { Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(18.dp)) },
        onClick = onClick,
        modifier = Modifier.heightIn(min = TouchTarget),
    )
}

/** `.dxf-stk-checks`: what shows through a sticker's transparent parts, in 8 dp squares. */
internal fun Modifier.checkerboard(ground: Color, square: Color): Modifier = background(ground).drawBehind {
    val side = 8.dp.toPx()
    var y = 0f
    var row = 0
    while (y < size.height) {
        var x = if (row % 2 == 0) 0f else side
        while (x < size.width) {
            drawRect(square, Offset(x, y), Size(minOf(side, size.width - x), minOf(side, size.height - y)))
            x += side * 2
        }
        y += side
        row++
    }
}
