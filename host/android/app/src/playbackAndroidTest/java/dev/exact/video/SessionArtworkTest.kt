package dev.exact.video

import android.graphics.Bitmap
import android.media.session.MediaController
import android.net.Uri
import android.os.Looper
import android.os.SystemClock
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.BitmapLoader
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.session.MediaSession
import androidx.test.platform.app.InstrumentationRegistry
import com.google.common.util.concurrent.SettableFuture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class SessionArtworkTest {
    private class StationPlayer : SimpleBasePlayer(Looper.getMainLooper()) {
        private var metadata = MediaMetadata.EMPTY

        fun station(title: String, image: ByteArray? = null) {
            metadata = MediaMetadata.Builder().setTitle(title).setArtworkData(image, MediaMetadata.PICTURE_TYPE_FRONT_COVER).build()
            invalidateState()
        }

        override fun getState(): State {
            val item = MediaItem.Builder().setMediaId(metadata.title.toString()).build()
            return State.Builder().setAvailableCommands(Player.Commands.Builder().addAll(
                Player.COMMAND_GET_TIMELINE, Player.COMMAND_GET_CURRENT_MEDIA_ITEM, Player.COMMAND_GET_METADATA).build())
                .setPlaylist(listOf(MediaItemData.Builder(item.mediaId).setMediaItem(item).setMediaMetadata(metadata).build()))
                .setPlaybackState(Player.STATE_READY).build()
        }
    }

    @Test fun lateEmbeddedImageCannotRepublishThePreviousStationToAndroid() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val pending = SettableFuture.create<Bitmap>()
        val requested = CountDownLatch(1)
        val images = object : BitmapLoader {
            override fun supportsMimeType(mimeType: String) = true
            override fun decodeBitmap(data: ByteArray) = pending.also { requested.countDown() }
            override fun loadBitmap(uri: Uri) = error("unexpected cover URI")
        }
        lateinit var player: StationPlayer
        lateinit var session: MediaSession
        instrumentation.runOnMainSync {
            player = StationPlayer()
            player.station("A", byteArrayOf(1))
            session = MediaSession.Builder(context, player).setBitmapLoader(SessionArtwork(images) { images }).build()
        }
        try {
            val card = MediaController(context, session.platformToken)
            assertTrue(requested.await(5, TimeUnit.SECONDS))
            instrumentation.runOnMainSync { player.station("B") }
            val deadline = SystemClock.elapsedRealtime() + 5000
            while (card.metadata?.description?.title != "B" && SystemClock.elapsedRealtime() < deadline) SystemClock.sleep(10)
            assertEquals("B", card.metadata?.description?.title)
            instrumentation.runOnMainSync { pending.set(Bitmap.createBitmap(2, 2, Bitmap.Config.ARGB_8888)) }
            instrumentation.waitForIdleSync()
            assertEquals("B", card.metadata?.description?.title)
            assertNull(card.metadata?.description?.iconBitmap)
        } finally { instrumentation.runOnMainSync { session.release() } }
    }
}
