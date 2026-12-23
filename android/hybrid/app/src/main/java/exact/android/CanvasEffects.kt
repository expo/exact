package exact.android

import java.nio.ByteBuffer

/** Forget the effects a scene's nodes carry, when another session takes the canvas over. */
internal fun SceneState.clearEffects() {
    if (EXACT_GRADIENTS_ENABLED) gradients.clear()
    if (EXACT_BACKDROP_BLUR_ENABLED) backdrops.clear()
    if (EXACT_PRESS_FEEDBACK_ENABLED) presses.clear()
}

/** Read the effect tails that follow the gradients, in the order the host writes them. */
internal fun SceneState.applyEffectTails(buf: ByteBuffer, whole: Boolean) {
    if (EXACT_BACKDROP_BLUR_ENABLED) backdrops.applyTail(buf, whole)
    if (EXACT_PRESS_FEEDBACK_ENABLED) presses.applyTail(buf, whole)
}
