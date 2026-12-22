package com.gromi.app.ui.chat

import androidx.lifecycle.SavedStateHandle
import com.gromi.app.model.IncomingPreview
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PreviewViewerTest {
    @Test
    fun onlyTheOpenPreviewUpgradesAndOnlyTheFinalMessageIsRestored() {
        val saved = SavedStateHandle()
        val viewer = ImageViewerModel(saved)
        val pending = ViewerTarget.Dm("hint", "hint", "uploading")
        viewer.open(pending)
        assertNull(ImageViewerModel(saved).target)
        val failed = IncomingPreview("hint", "failed", true, false, null)
        viewer.followPreview(listOf(failed))
        assertEquals(pending.copy(pending = "failed"), viewer.target)
        val done = listOf(failed.copy(completed = "final"))
        viewer.followPreview(done)
        assertEquals(ViewerTarget.Dm("final", "hint"), viewer.target)
        assertEquals(ViewerTarget.Dm("final"), ImageViewerModel(saved).target)
        viewer.open(pending)
        viewer.followPreview(emptyList())
        viewer.followPreview(done)
        assertNull(viewer.target)
        viewer.open(pending)
        viewer.close()
        viewer.followPreview(done)
        assertNull(viewer.target)
    }
}
