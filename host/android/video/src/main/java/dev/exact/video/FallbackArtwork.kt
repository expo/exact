package dev.exact.video

import android.graphics.Bitmap
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.ForwardingSimpleBasePlayer
import androidx.media3.common.Player
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.BitmapLoader
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.MoreExecutors
import java.util.concurrent.CancellationException

/** Apply the bundled cover after ExoPlayer merges the item's and the stream's metadata. */
@OptIn(UnstableApi::class)
class FallbackArtwork(private val images: BitmapLoader, private val cover: () -> Uri) : BitmapLoader by images {
    override fun loadBitmapFromMetadata(metadata: MediaMetadata): ListenableFuture<Bitmap> {
        val primary = images.loadBitmapFromMetadata(metadata) ?: return images.loadBitmap(cover())
        val fallback = cover()
        if (metadata.artworkData == null && metadata.artworkUri == fallback) return primary
        return Futures.catchingAsync(primary, Exception::class.java, { error ->
            if (error is CancellationException) Futures.immediateCancelledFuture()
            else images.loadBitmap(fallback)
        }, MoreExecutors.directExecutor())
    }
}

/** Expose the effective cover to controllers while leaving stream metadata free to arrive later. */
@OptIn(UnstableApi::class)
class CoverPlayer(player: Player, cover: Uri) : ForwardingSimpleBasePlayer(player) {
    var cover = cover
        set(value) {
            if (value == field) return
            field = value
            invalidateState()
        }

    override fun getState(): State {
        val state = super.getState()
        val metadata = state.currentMetadata
        if (state.timeline.isEmpty || metadata.artworkData != null || metadata.artworkUri != null) return state
        return state.buildUpon().setPlaylist(state.timeline, state.currentTracks,
            metadata.buildUpon().setArtworkUri(cover).build()).build()
    }
}
