@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.view.View
import java.nio.ByteBuffer

/** No video of this app leaves its page. */
internal const val VIDEO_PICTURE = false
typealias PictureActivity = PlaybackLevelActivity

internal inline fun PictureActivity.bindPicture(
    videos: ExactVideoHost, scene: SceneState, page: View, holdSize: (Boolean) -> Unit,
    tell: (node: Int, generation: Int, event: Int, value: String) -> Unit,
) {}
internal inline fun PictureActivity.readPicture(buf: ByteBuffer) {}
internal inline fun PictureActivity.offerPicture(handle: Long) {}
