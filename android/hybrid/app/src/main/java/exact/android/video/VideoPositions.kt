package exact.android

internal fun atEnd(positionMs: Int, durationMs: Int) = durationMs > 0 && positionMs >= durationMs

internal class SavedPlaybackPosition(
    val generation: Int,
    val src: String,
    val bundled: Boolean,
    var positionMs: Int,
    var completed: Boolean,
    var ended: Boolean,
    val durationMs: Int,
    var userPausedOverride: Boolean? = null,
    var userMutedOverride: Boolean? = null,
    var authoredPaused: Boolean = true,
    var authoredMuted: Boolean = false,
    var authoredPosition: Float = -1f,
) {
    /** The app moved the video while it had no player. The next one makes the move. */
    var moved = false

    fun move(ms: Int) {
        moved = true
        positionMs = ms
        completed = atEnd(ms, durationMs)
    }
}

internal class VideoPositionStore {
    private val positions = HashMap<Int, SavedPlaybackPosition>(4)

    fun save(
        nodeId: Int,
        generation: Int,
        src: String,
        bundled: Boolean,
        positionMs: Int,
        completed: Boolean,
        ended: Boolean = completed,
        durationMs: Int = 0,
        controls: Boolean = false,
        userPausedOverride: Boolean? = null,
        userMutedOverride: Boolean? = null,
        authoredPaused: Boolean = true,
        authoredMuted: Boolean = false,
        authoredPosition: Float = -1f,
        current: ExactVideoHost.VideoSpec? = null,
    ) {
        if (src.isEmpty()) return
        positions[nodeId] = SavedPlaybackPosition(
            generation = generation,
            src = src,
            bundled = bundled,
            positionMs = positionMs.coerceAtLeast(0),
            completed = completed,
            ended = ended,
            durationMs = durationMs,
            userPausedOverride = if (controls) userPausedOverride else null,
            userMutedOverride = if (controls) userMutedOverride else null,
            authoredPaused = authoredPaused,
            authoredMuted = authoredMuted,
            authoredPosition = authoredPosition,
        )
        // The same delta can change playback and take the view off screen.
        // In that case the binding still has the previous authored values.
        current?.let { reconcileSpec(nodeId, it) }
    }

    fun peek(nodeId: Int, generation: Int, src: String, bundled: Boolean): SavedPlaybackPosition? {
        val saved = positions[nodeId] ?: return null
        if (saved.generation != generation || saved.src != src || saved.bundled != bundled) {
            positions.remove(nodeId)
            return null
        }
        return saved
    }

    /** Applies what the app changed since this playhead was saved. */
    fun reconcileSpec(nodeId: Int, spec: ExactVideoHost.VideoSpec) {
        val saved = positions[nodeId] ?: return
        if (saved.src != spec.src || saved.bundled != spec.bundled) {
            positions.remove(nodeId)
            return
        }
        if ((!spec.background && !spec.controls) || saved.authoredPaused != spec.paused) saved.userPausedOverride = null
        if (!spec.controls || saved.authoredMuted != spec.muted) saved.userMutedOverride = null
        if (saved.authoredPosition != spec.position) spec.positionMs?.let(saved::move)
        // Play starts over only if the seek left the playhead at the end.
        if (saved.authoredPaused && !spec.paused) {
            if (saved.completed) saved.positionMs = 0
            saved.completed = false
            saved.ended = false
        }
        saved.authoredPaused = spec.paused
        saved.authoredMuted = spec.muted
        saved.authoredPosition = spec.position
    }

    fun consume(nodeId: Int, generation: Int, src: String, bundled: Boolean): SavedPlaybackPosition? {
        val saved = peek(nodeId, generation, src, bundled) ?: return null
        positions.remove(nodeId)
        return saved
    }

    fun retainWhere(predicate: (Int, SavedPlaybackPosition) -> Boolean) {
        val it = positions.entries.iterator()
        while (it.hasNext()) {
            val e = it.next()
            if (!predicate(e.key, e.value)) it.remove()
        }
    }

    fun at(nodeId: Int) = positions[nodeId]

    fun remove(nodeId: Int) {
        positions.remove(nodeId)
    }

    fun clear() {
        positions.clear()
    }

    fun size(): Int = positions.size
}
