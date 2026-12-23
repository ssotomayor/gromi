package com.gromi.app.ui.chat

import com.gromi.app.model.Sticker
import com.gromi.app.model.StickerShelf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class StickerLogicTest {
    private fun sticker(name: String) = Sticker("id-$name", name, "media:$name.png")

    @Test
    fun theSearchReadsANameWithOrWithoutItsColons() {
        val all = listOf(sticker("gromi_hola"), sticker("leche"), sticker("gromi_dj"))
        fun names(query: String) = matchingStickers(all, query).map { it.shortcode }
        assertEquals(listOf("gromi_hola", "leche", "gromi_dj"), names(""))
        assertEquals(listOf("gromi_hola", "gromi_dj"), names(" GROMI"))
        assertEquals(listOf("leche"), names(":leche:"))
        assertTrue(names("pepe").isEmpty())
    }

    @Test
    fun aStickerOneByteOverTheLimitNeverReadsAsFitting() {
        val fits = stickerWeight(84_000, 256_000)
        assertEquals(84L to 256L, fits.usedKb to fits.limitKb)
        assertFalse(fits.over)
        assertFalse(stickerWeight(256_000, 256_000).over)
        val over = stickerWeight(256_001, 256_000)
        assertEquals(257L to 256L, over.usedKb to over.limitKb)
        assertTrue(over.over)
        assertEquals(1f, over.fraction, 0f)
    }

    @Test
    fun fourColumnsOnlyWhereFourNamesFit() {
        assertEquals(3, stickerColumns(388f))
        assertEquals(4, stickerColumns(460f))
    }

    @Test
    fun onlyANewStickerOrANewErrorAnswers() {
        val shelf = StickerShelf("g", listOf(sticker("wave")))
        assertEquals(StickerAnswer.Made, stickerAnswer(shelf, "wave", taken = false, error = null, before = null))
        assertNull(stickerAnswer(shelf, "wave", taken = true, error = null, before = null))
        assertNull(stickerAnswer(shelf, "hola", taken = false, error = "old", before = "old"))
        assertEquals(StickerAnswer.Refused("no"), stickerAnswer(shelf, "wave", taken = true, error = "no", before = "old"))
    }
}
