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
    private val rotation = FloatArray(12)
    private var closed = false
    private var tracked = false
    private var last = Long.MIN_VALUE

    @Synchronized
    fun accept(time: Long, detect: () -> FaceLandmarkerResult) {
        if (closed || time <= last) return
        val frame = detect()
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
    private fun head(matrix: FloatArray) {
        if (matrix.size != 16) return
        val m = rotation
        for (offset in 0..8 step 4) {
            val x = matrix[offset]
            val y = matrix[offset + 1]
            val z = matrix[offset + 2]
            val length = sqrt(x * x + y * y + z * z)
            if (!length.isFinite() || length == 0f) return
            m[offset] = x / length
            m[offset + 1] = y / length
            m[offset + 2] = z / length
        }
        val trace = m[0] + m[5] + m[10]
        if (trace > 0f) {
            values[52] = m[6] - m[9]
            values[53] = m[8] - m[2]
            values[54] = m[1] - m[4]
            values[55] = 1f + trace
        } else {
            val i = when {
                m[0] >= m[5] && m[0] >= m[10] -> 0
                m[5] >= m[10] -> 1
                else -> 2
            }
            val j = (i + 1) % 3
            val k = (i + 2) % 3
            fun at(row: Int, col: Int) = m[col * 4 + row]
            values[52 + i] = 1f + at(i, i) - at(j, j) - at(k, k)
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
