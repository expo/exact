package exact.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.MediaPlayer
import android.media.session.MediaController
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper

internal const val BACKGROUND_PLAYBACK = true

/** One transport for the videos and sounds of a scene. Callbacks from a retired session cannot control a new player. */
internal open class StoryHost {
    private var owner: MediaPlayer? = null
    private var session: MediaSession? = null
    private var abandon: (() -> Unit)? = null
    private var pauseOwner: (() -> Unit)? = null

    /** Runs when another app takes the audio focus. A sound can be heard beside the owner. */
    var focusLost: (() -> Unit)? = null

    /** The owner plays, and holds the audio focus while it does. */
    val playing get() = abandon != null

    fun owns(player: MediaPlayer?) = player != null && player === owner

    /** `pauses` tells whether the player stops when another one takes the transport. */
    fun claim(
        context: Context, player: MediaPlayer, pauses: Boolean = true, transport: (Boolean) -> Unit,
    ): Boolean {
        if (!owns(player)) {
            pauseOwner?.invoke()
            releaseStory(owner)
            owner = player
            val media = MediaSession(context, "Story")
            session = media
            media.setCallback(object : MediaSession.Callback() {
                override fun onPlay() { if (session === media) transport(true) }
                override fun onPause() { if (session === media) transport(false) }
                override fun onStop() {
                    if (session !== media) return
                    transport(false)
                    releaseStory(player)
                }
            })
            if (pauses) pauseOwner = { transport(false) }
        }
        if (abandon != null) return true
        val manager = context.getSystemService(AudioManager::class.java)
        val media = checkNotNull(session)
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build())
            .setOnAudioFocusChangeListener { change ->
                // Android lowers the volume by itself for a short sound of another app.
                val lost = change < 0 && change != AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK
                if (lost && session === media) {
                    focusLost?.invoke()
                    transport(false)
                    releaseStory(player)
                }
            }.build()
        if (manager.requestAudioFocus(request) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            releaseStory(player)
            return false
        }
        abandon = { manager.abandonAudioFocusRequest(request) }
        return true
    }

    /** `payload` is the source, and after it the title, artist and album that the app set. */
    fun publish(context: Context, player: MediaPlayer, payload: String, rate: Float, playing: Boolean) {
        if (!owns(player)) return
        val media = session ?: return
        val labels = payload.split('\u0000')
        val title = labels.getOrNull(1).orEmpty().ifEmpty {
            context.applicationInfo.loadLabel(context.packageManager).toString()
        }
        media.setMetadata(MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, labels.getOrNull(2))
            .putString(MediaMetadata.METADATA_KEY_ALBUM, labels.getOrNull(3))
            .putLong(MediaMetadata.METADATA_KEY_DURATION, player.duration.toLong()).build())
        val state = if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
        media.setPlaybackState(PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE)
            .setState(state, player.currentPosition.toLong(), if (playing) rate else 0f).build())
        if (!playing) {
            abandon?.invoke()
            abandon = null
        } else if (!media.isActive) {
            media.isActive = true
            context.startForegroundService(Intent(context, PlaybackService::class.java)
                .putExtra("session", media.sessionToken))
        }
    }

    fun releaseStory(player: MediaPlayer?) {
        if (!owns(player)) return
        abandon?.invoke()
        abandon = null
        pauseOwner = null
        owner = null
        session?.release()
        session = null
    }
}

/** The notification controls the mounted player through its token. No Activity crosses the boundary. */
class PlaybackService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private var controller: MediaController? = null
    private var observer: MediaController.Callback? = null
    private var wasPlaying = true
    private var shown: Any? = null
    private var lastStart = 0
    private val expire = Runnable { controller?.transportControls?.stop() }

    override fun onBind(intent: Intent?) = null

    @Suppress("DEPRECATION")
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStart = startId
        val token = intent?.getParcelableExtra<MediaSession.Token>("session")
        if (token == null) {
            stopSelf(startId)
            return START_NOT_STICKY
        }
        if (intent.action != null) {
            val current = controller
            if (current == null) stopSelf(startId)
            else if (current.sessionToken == token) {
                if (intent.action == "play") current.transportControls.play() else current.transportControls.pause()
            }
            return START_NOT_STICKY
        }
        detach()
        val next = MediaController(this, token)
        controller = next
        val callback = object : MediaController.Callback() {
            override fun onSessionDestroyed() {
                if (controller !== next) return
                detach()
                // Another player may have asked for a start by now. Android ends an app whose service stops before it.
                stopSelf(lastStart)
            }
            override fun onPlaybackStateChanged(state: PlaybackState?) = show(next)
            override fun onMetadataChanged(metadata: MediaMetadata?) = show(next)
        }
        observer = callback
        next.registerCallback(callback)
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel("playback", "Playback", NotificationManager.IMPORTANCE_LOW))
        show(next, starting = true)
        if (next.playbackState == null) stopSelf(startId)
        return START_NOT_STICKY
    }

    private fun show(current: MediaController, starting: Boolean = false) {
        if (current !== controller) return
        val playing = current.playbackState?.state == PlaybackState.STATE_PLAYING
        val metadata = current.metadata
        val title = metadata?.getString(MediaMetadata.METADATA_KEY_TITLE)
        val artist = metadata?.getString(MediaMetadata.METADATA_KEY_ARTIST)
        // Android drops notifications that follow each other closely, as a volume slider would send them.
        val next = Triple(title, artist, playing)
        if (!starting && next == shown) return
        shown = next
        val action = if (playing) "pause" else "play"
        val icon = if (playing) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play
        val press = PendingIntent.getService(this, 0, Intent(this, PlaybackService::class.java)
            .setAction(action).putExtra("session", current.sessionToken),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val notification = Notification.Builder(this, "playback")
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(title)
            .setContentText(artist)
            .setStyle(Notification.MediaStyle().setMediaSession(current.sessionToken).setShowActionsInCompactView(0))
            .setOnlyAlertOnce(true)
            .addAction(Notification.Action.Builder(icon, action.replaceFirstChar { it.uppercase() }, press).build())
            .build()
        // A focus loss can leave a metadata callback queued after the app loses permission to start a service.
        if (starting) startForeground(1, notification)
        else getSystemService(NotificationManager::class.java).notify(1, notification)
        if (playing == wasPlaying) return
        wasPlaying = playing
        if (playing) main.removeCallbacks(expire) else main.postDelayed(expire, 300_000)
    }

    private fun detach() {
        wasPlaying = true
        main.removeCallbacks(expire)
        observer?.let { controller?.unregisterCallback(it) }
        controller = null
        observer = null
    }

    override fun onDestroy() {
        detach()
        super.onDestroy()
    }
}
