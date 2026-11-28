package dev.exact.video

import android.graphics.Bitmap
import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.BitmapLoader
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RuntimeEnvironment
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.IOException

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31], manifest = Config.NONE)
class FallbackArtworkTest {
    @Test fun replacingTheGenerationUpdatesTheSessionsCoverForAnUnchangedStream() {
        val player = ExoPlayer.Builder(RuntimeEnvironment.getApplication()).build()
        try {
            player.setMediaItem(MediaItem.fromUri("https://example.com/station"))
            val first = Uri.parse("file:///first/cover.png")
            val next = Uri.parse("file:///next/cover.png")
            val sessionPlayer = CoverPlayer(player, first)
            assertEquals(first, sessionPlayer.mediaMetadata.artworkUri)
            var published: Uri? = null
            sessionPlayer.addListener(object : Player.Listener {
                override fun onMediaMetadataChanged(metadata: MediaMetadata) { published = metadata.artworkUri }
            })
            sessionPlayer.cover = next
            assertEquals(next, published)
            assertEquals(null, player.currentMediaItem!!.mediaMetadata.artworkUri)
        } finally { player.release() }
    }

    @Test fun embeddedCoverWinsAndMissingOrBrokenArtUsesTheActiveGeneration() {
        val photo = Bitmap.createBitmap(2, 1, Bitmap.Config.ARGB_8888)
        val bundled = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
        val loaded = mutableListOf<Uri>()
        val images = object : BitmapLoader {
            override fun supportsMimeType(mimeType: String) = true
            override fun decodeBitmap(data: ByteArray) = Futures.immediateFuture(photo)
            override fun loadBitmap(uri: Uri): ListenableFuture<Bitmap> {
                loaded += uri
                return if (uri.lastPathSegment == "broken") Futures.immediateFailedFuture(IOException())
                    else Futures.immediateFuture(bundled)
            }
        }
        var root = "one"
        val loader = FallbackArtwork(images) { Uri.parse("file:///$root/cover.png") }
        val embedded = MediaMetadata.Builder().setArtworkData(byteArrayOf(1), MediaMetadata.PICTURE_TYPE_FRONT_COVER).build()
        assertSame(photo, loader.loadBitmapFromMetadata(embedded).get())
        assertEquals(emptyList<Uri>(), loaded)
        assertSame(bundled, loader.loadBitmapFromMetadata(MediaMetadata.EMPTY).get())
        root = "two"
        val broken = MediaMetadata.Builder().setArtworkUri(Uri.parse("file:///broken")).build()
        assertSame(bundled, loader.loadBitmapFromMetadata(broken).get())
        assertEquals(listOf("/one/cover.png", "/broken", "/two/cover.png"), loaded.map { it.path })
    }
}
