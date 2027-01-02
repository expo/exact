package exact.android

import android.content.Context
import android.content.res.AssetManager
import android.graphics.ImageDecoder
import android.util.Log
import java.nio.ByteBuffer

internal const val SIGNED_PICTURES = true

internal fun Context.pictureFiles(apk: AssetManager): ReleasePictures {
    val launch = delivery
    return ReleasePictures(launch.files, apk) { name ->
        checkNotNull(DeliveryNative.files(launch.pictureSession, name)).single()
    }
}

/** Only an image store needs a callback into the verified release. */
internal class ReleasePictures(
    private val files: ReleaseFiles,
    private val apk: AssetManager,
    private val read: (String) -> ByteArray?,
) {
    fun picture(path: String): ByteArray? {
        if (files.update.get() == null) return null
        val name = path.removePrefix("app_")
        check(!name.contains('\n') && !name.contains('\r'))
        return read(name)
    }

    fun pictureSource(path: String): ImageDecoder.Source? = try {
        val bytes = picture(path)
        if (bytes == null) ImageDecoder.createSource(apk, path)
        else ImageDecoder.createSource(ByteBuffer.wrap(bytes))
    } catch (failure: IllegalStateException) {
        Log.w("ExactDelivery", "Cannot read $path: ${failure.message}")
        null
    }
}
