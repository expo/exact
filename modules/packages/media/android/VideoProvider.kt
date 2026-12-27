package exact.modules.exact_media

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.os.Handler
import android.os.HandlerThread
import exact.android.ExactModuleContext
import exact.android.ExactPermissionDenied
import java.io.File
import java.util.UUID
import kotlin.coroutines.suspendCoroutine

/** Owns the movies of a session. Every field below belongs to the camera thread. */
internal class VideoProvider : AutoCloseable {
    companion object {
        const val NOT_RECORDING = "NotRecording: start a video recording first"
        const val MAX_DURATION_MS = 10 * 60 * 1000L
    }

    private val looper = lazy { HandlerThread("exact-video").apply { start() }.looper }
    private val thread by lazy { Handler(looper.value) }
    private var current: MovieTake? = null
    private val clips = ArrayList<File>()

    private suspend fun <T> onThread(block: () -> T): T =
        suspendCoroutine { reply -> thread.post { reply.resumeWith(runCatching(block)) } }

    suspend fun startVideoRecording(context: ExactModuleContext,
        facingMode: VideoFacingMode?,
        width: Long?,
        height: Long?,
        frameRate: Double?,
        maxDuration: Long?,
    ) {
        val activity = checkNotNull(context.androidContext) as Activity
        val wish = MovieWish(
            facingMode == VideoFacingMode.ENVIRONMENT,
            pictureSize(width, height),
            frameRate ?: 30.0,
            (maxDuration ?: MAX_DURATION_MS).coerceIn(1, MAX_DURATION_MS).toInt(),
        )
        val folder = File(activity.cacheDir, "tmp")
        val take = MovieTake(context, activity, thread, wish, File(folder, "${UUID.randomUUID()}.mp4"))
        onThread {
            check(current?.lost != false) { "AlreadyRecording: stop the current video recording first" }
            current = take
        }
        try {
            for (name in listOf(Manifest.permission.CAMERA, Manifest.permission.RECORD_AUDIO)) {
                val granted = activity.checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED
                if (!granted && !context.requestPermission(name)) throw ExactPermissionDenied("Allow $name for this app in Settings")
            }
            folder.mkdirs()
            // The screen that asked can go while the camera opens, and nobody would stop the recording.
            context.onStop { thread.post(take::abandon) }
            take.open()
        } catch (error: Throwable) {
            onThread { take.end() }
            throw error
        }
    }

    suspend fun stopVideoRecording(context: ExactModuleContext): RecordingOutput = onThread {
        val take = checkNotNull(current) { NOT_RECORDING }
        current = null
        take.end()
        check(!take.lost) { NOT_RECORDING }
        clips.add(take.file)
        describe(take.file)
    }

    /** The clips last as long as the session, as on iOS. */
    override fun close() {
        if (!looper.isInitialized()) return
        thread.post {
            current?.let {
                it.end()
                clips.add(it.file)
            }
            for (clip in clips) clip.delete()
        }
        looper.value.quitSafely()
    }
}

/** Reads the finished file, so that the answer is what was written and not what was asked. */
private fun describe(file: File): RecordingOutput = MediaMetadataRetriever().use { movie ->
    movie.setDataSource(file.path)
    fun number(key: Int) = checkNotNull(movie.extractMetadata(key)).toLong()
    val width = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)
    val height = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)
    val turned = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION) % 180 != 0L
    RecordingOutput(
        durationMs = number(MediaMetadataRetriever.METADATA_KEY_DURATION),
        fragmentedMp4 = false,
        path = "app:/tmp/${file.name}",
        width = if (turned) height else width,
        height = if (turned) width else height,
        frameRate = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_FRAME_COUNT) * 1e6 / pictureTrackUs(file),
        size = file.length(),
    )
}

/** The length of the pictures. The sound can begin before them, so the file can be longer. */
private fun pictureTrackUs(file: File): Long {
    val movie = MediaExtractor()
    try {
        movie.setDataSource(file.path)
        return (0 until movie.trackCount).map(movie::getTrackFormat)
            .first { it.getString(MediaFormat.KEY_MIME)?.startsWith("video/") == true }
            .getLong(MediaFormat.KEY_DURATION)
    } finally {
        movie.release()
    }
}
