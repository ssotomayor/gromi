package com.gromi.app.ui.server

import com.gromi.app.model.CleanupOutcome
import com.gromi.app.model.ServerSettingsAsk
import com.gromi.app.model.ServerSettingsForm
import com.gromi.app.model.StorageCleanup
import com.gromi.app.model.StorageOver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ServerSettingsLogicTest {
    private val saved = ServerSettingsForm(
        name = "purple-fox-42", description = "", listedPublic = true, lat = "", lon = "", mediaMb = "2048",
        uploadKb = "10000", avatarKb = "2000", stickerKb = "2000", fileDays = "30", imageDays = "", messageDays = "365", deleteOldest = false,
        maxGuilds = "5", maxTotalGuilds = "", operatorsOnly = false,
    )

    @Test
    fun onlyTheSectionsThatMovedAreMarked() {
        assertEquals(emptyList<ServerSection>(), unsavedSections(saved, saved))
        assertEquals(emptyList<ServerSection>(), unsavedSections(null, saved))
        assertEquals(
            listOf(ServerSection.Identity, ServerSection.Storage),
            unsavedSections(saved, saved.copy(lat = "1", deleteOldest = true)),
        )
        assertEquals(listOf(ServerSection.Uploads), unsavedSections(saved, saved.copy(stickerKb = "1000")))
    }

    @Test
    fun anUploadSizeIsTypedInMbAndKeptInKb() {
        assertEquals("2097", kbOf("2.097"))
        assertEquals("1500", kbOf("1,5"))
        assertEquals(UNSET, kbOf(UNSET))
        assertEquals("2.097", mbTyped("2097"))
        assertEquals("10", mbTyped("10000"))
    }

    @Test
    fun anEmptiedNumberIsNotNoLimit() {
        assertEquals(UNSET, numberTyped("", decimal = false))
        assertEquals("12", numberTyped("1a2.", decimal = false))
        assertEquals("1.5", numberTyped("1.5", decimal = true))
    }

    @Test
    fun freeingSpaceTakesOnlyTheKindsLeftOn() {
        val found = StorageCleanup(
            90, 90, 3, 0, "3 MB", "0 MB",
            CleanupOutcome("3 MB", "7 MB"), CleanupOutcome("0 MB", "10 MB"), CleanupOutcome("3 MB", "7 MB"), done = false,
        )
        assertEquals("3 MB", cleanupOutcome(found, pictures = true, files = true)?.freed)
        assertNull("no file is that old", cleanupOutcome(found, pictures = false, files = true))
        assertNull(cleanupOutcome(found, pictures = false, files = false))
    }

    @Test
    fun aLowerLimitDeletesOnlyWhenToldTo() {
        val over = ServerSettingsAsk("", "", null, null, null, StorageOver("256 MB", "213 MB", alwaysFrees = false))
        assertFalse(asksToDelete(over, free = false))
        assertTrue(asksToDelete(over, free = true))
        assertTrue(asksToDelete(over.copy(over = over.over?.copy(alwaysFrees = true)), free = false))
        assertTrue(asksToDelete(over.copy(over = null, historyDays = 30), free = false))
    }

    @Test
    fun theFormStartsAgainOnlyWhenWhatTheServerHoldsMoves() {
        val typed = saved.copy(name = "typed")
        assertEquals(saved, adoptSaved(null, saved, null))
        assertEquals("a recreated sheet keeps what was typed", typed, adoptSaved(null, saved, typed))
        assertEquals(typed, adoptSaved(saved, saved, typed))
        val elsewhere = saved.copy(fileDays = "7")
        assertEquals(elsewhere, adoptSaved(saved, elsewhere, typed))
        assertEquals(typed, adoptSaved(saved, null, typed))
        assertNull(adoptSaved(null, null, null))
    }

    @Test
    fun theFormSurvivesRecreation() {
        assertEquals(saved, ServerFormCodec.decode(ServerFormCodec.encode(saved)))
        assertNull(ServerFormCodec.decode(listOf("x")))
    }
}
