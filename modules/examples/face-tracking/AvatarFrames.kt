package exact.local.avatar

import com.google.mediapipe.tasks.vision.facelandmarker.FaceLandmarkerResult
import kotlin.math.sqrt

private val slots = listOf(
    "browDownLeft", "browDownRight", "browInnerUp", "browOuterUpLeft",
    "browOuterUpRight", "cheekPuff", "cheekSquintLeft", "cheekSquintRight",
    "eyeBlinkLeft", "eyeBlinkRight", "eyeLookDownLeft", "eyeLookDownRight",
    "eyeLookInLeft", "eyeLookInRight", "eyeLookOutLeft", "eyeLookOutRight",
    "eyeLookUpLeft", "eyeLookUpRight", "eyeSquintLeft", "eyeSquintRight",
    "eyeWideLeft", "eyeWideRight", "jawForward", "jawLeft",
    "jawOpen", "jawRight", "mouthClose", "mouthDimpleLeft",
    "mouthDimpleRight", "mouthFrownLeft", "mouthFrownRight", "mouthFunnel",
    "mouthLeft", "mouthLowerDownLeft", "mouthLowerDownRight", "mouthPressLeft",
    "mouthPressRight", "mouthPucker", "mouthRight", "mouthRollLower",
    "mouthRollUpper", "mouthShrugLower", "mouthShrugUpper", "mouthSmileLeft",
    "mouthSmileRight", "mouthStretchLeft", "mouthStretchRight", "mouthUpperUpLeft",
    "mouthUpperUpRight", "noseSneerLeft", "noseSneerRight", "tongueOut",
).withIndex().associate { it.value to it.index }

/** One instance per capture. The renderer borrows the array until it returns. */
class AvatarFrames(private val receive: (Double, FloatArray?) -> Unit) : AutoCloseable {
    private val values = FloatArray(64)
    private var closed = false
    private var tracked = false
    private var last = Long.MIN_VALUE

    @Synchronized
    fun accept(frame: FaceLandmarkerResult) {
        val time = frame.timestampMs()
        if (closed || time <= last) return
        last = time
        val weights = frame.faceBlendshapes().orElse(emptyList()).firstOrNull()
        if (weights.isNullOrEmpty()) {
            reset()
            return
        }
        values.fill(0f)
        for (weight in weights) {
            val slot = slots[weight.categoryName()] ?: continue
            val score = weight.score()
            if (score.isFinite()) values[slot] = score.coerceIn(0f, 1f)
        }
        // The landmarker reports no eye transforms.
        values[59] = 1f
        values[63] = 1f
        values[55] = 1f
        frame.facialTransformationMatrixes().orElse(emptyList()).firstOrNull()?.let { head(it) }
        tracked = true
        receive(time / 1000.0, values)
    }

    // The Android task packs the canonical-to-camera matrix by column.
    // Choose the largest quaternion component to avoid division near zero.
    private fun head(m: FloatArray) {
        if (m.size != 16) return
        val trace = m[0] + m[5] + m[10]
        val i = when {
            m[0] >= m[5] && m[0] >= m[10] -> 0
            m[5] >= m[10] -> 1
            else -> 2
        }
        val j = (i + 1) % 3
        val k = (i + 2) % 3
        val scale = sqrt(m[0] * m[0] + m[1] * m[1] + m[2] * m[2])
        if (!scale.isFinite() || scale == 0f) return
        fun at(row: Int, col: Int) = m[col * 4 + row]
        if (trace > 0f) {
            values[52] = m[6] - m[9]
            values[53] = m[8] - m[2]
            values[54] = m[1] - m[4]
            values[55] = scale + trace
        } else {
            values[52 + i] = scale + at(i, i) - at(j, j) - at(k, k)
            values[52 + j] = at(i, j) + at(j, i)
            values[52 + k] = at(i, k) + at(k, i)
            values[55] = at(k, j) - at(j, k)
        }
        var squared = 0f
        for (n in 52..55) squared += values[n] * values[n]
        val norm = sqrt(squared)
        if (norm.isFinite() && norm > 0f) {
            for (n in 52..55) values[n] /= norm
        } else {
            values.fill(0f, 52, 55)
            values[55] = 1f
        }
    }

    private fun reset() {
        if (!tracked) return
        tracked = false
        receive(last / 1000.0, null)
    }

    @Synchronized
    override fun close() {
        closed = true
        reset()
    }
}
