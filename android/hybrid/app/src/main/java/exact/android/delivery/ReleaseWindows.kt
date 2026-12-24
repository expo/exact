package exact.android

import android.content.res.AssetManager
import android.util.Log
import java.io.ByteArrayInputStream
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.Future

/** The files a build derives from one plan. An update replaces all of them or none. */
internal val PLAN_FILES = listOf("app.plan", "app.ibc", "vectors.bin")

/** [PLAN_FILES] of the selected update, or of the APK. Opening one waits for the selection. */
internal class ReleaseFiles(private val apk: AssetManager) {
    /** The selected update's files by name, or null when the embedded release runs. */
    @Volatile lateinit var update: Future<Map<String, ByteArray?>?>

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

    /** Opens a session at [url] from the selected release, or from the one [drop] selects. */
    inline fun open(url: String, open: (ReleaseFiles, String) -> Long): Long {
        // Windows open in turn: a second one must not pair its plan with a release dropped meanwhile.
        synchronized(this) {
            var start = url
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
                if (start != "/") {
                    // Another app can choose the URL, so its refusal says nothing about the release.
                    Log.w("ExactDelivery", "Opening the app without its link: ${refusal?.message}")
                    start = "/"
                    continue
                }
                if (opened || files.update.get() == null) {
                    if (refusal != null) throw refusal
                    return 0L
                }
                drop(refusal)
                start = url
            }
        }
    }
}
