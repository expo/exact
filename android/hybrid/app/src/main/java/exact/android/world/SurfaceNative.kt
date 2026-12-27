package exact.android

internal object SurfaceNative {
    /** The mounted surfaces, or null when they are as in the last answer. */
    @JvmStatic external fun takeShown(session: Long): ByteArray?

    /** Whether the page has the canvas, and so heard the text. */
    @JvmStatic external fun report(
        session: Long,
        node: Int,
        generation: Int,
        failed: Boolean,
        text: String,
        nowMs: Long,
    ): Boolean
}
