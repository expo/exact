package exact.android

import android.content.res.AssetManager
import android.graphics.ImageDecoder
import android.util.Log
import java.nio.ByteBuffer
import java.io.ByteArrayInputStream
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.Future

/** The files a build derives from one plan. An update replaces all of them or none. */
internal val PLAN_FILES = listOf("app.plan", "app.ibc", "vectors.bin")

/** [PLAN_FILES] of the selected update, or of the APK. Opening one waits for the selection. */
internal class ReleaseFiles(
    private val apk: AssetManager,
    private val read: (String) -> ByteArray?,
) {
    /** The selected update's files by name, or null when the embedded release runs. */
    @Volatile lateinit var update: Future<Map<String, ByteArray?>?>

    fun picture(path: String): ByteArray? {
        if (update.get() == null) return null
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

    fun open(name: String): InputStream {
        val files = update.get() ?: return apk.open(name)
        return ByteArrayInputStream(files[name] ?: throw FileNotFoundException("The update has no $name"))
    }
}

/**
 * The windows of a process, which all run one release. [drop] replaces an update that cannot
 * open one, and once a window is open nothing replaces its release.
 */
internal class ReleaseWindows(val files: ReleaseFiles, val drop: (Exception?) -> Unit) {
    var opened = false

    /**
     * Opens a session from the selected release, or from the one [drop] selects. The window's own
     * URL is null, and "/" replaces it if the release refuses to open.
     */
    inline fun open(open: (ReleaseFiles, String?) -> Long): Long {
        // Windows open in turn: a second one must not pair its plan with a release dropped meanwhile.
        synchronized(this) {
            var start: String? = null
            while (true) {
                val refusal = try {
                    val session = open(files, start)
                    if (session != 0L) {
                        opened = true
                        return session
                    }
                    null
                } catch (failure: IOException) {
                    failure
                } catch (failure: IllegalStateException) {
                    failure
                }
                if (start == null) {
                    // Another app can choose the URL, so its refusal says nothing about the release.
                    Log.w("ExactDelivery", "Trying the app's first page: ${refusal?.message}")
                    start = "/"
                    continue
                }
                if (opened || files.update.get() == null) {
                    if (refusal != null) throw refusal
                    return 0L
                }
                drop(refusal)
                start = null
            }
        }
    }
}
