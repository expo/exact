package exact.local.avatar

import com.google.mediapipe.tasks.components.containers.Category
import com.google.mediapipe.tasks.components.containers.NormalizedLandmark
import com.google.mediapipe.tasks.vision.facelandmarker.FaceLandmarkerResult
import java.io.File
import java.util.Optional
import kotlin.math.abs

private class Frame(val time: Long, val weights: List<Category>, val pose: FloatArray) :
    FaceLandmarkerResult() {
    override fun timestampMs() = time
    override fun faceLandmarks() = emptyList<List<NormalizedLandmark>>()
    override fun faceBlendshapes(): Optional<List<List<Category>>> = when {
        weights.isNotEmpty() -> Optional.of(listOf(weights))
        time % 2L == 0L -> Optional.empty()
        else -> Optional.of(emptyList())
    }
    override fun facialTransformationMatrixes() = Optional.of(listOf(pose))
}

private fun AvatarFrames.accept(frame: Frame) = accept(frame.time) { frame }

private fun checkTurns(scores: List<Category>) {
    var head = FloatArray(4)
    val frames = AvatarFrames { _, v -> if (v != null) head = v.copyOfRange(52, 56) }
    var time = 0L
    for (scale in listOf(floatArrayOf(1f, 1f, 1f), floatArrayOf(1f, 1.1f, 0.9f))) {
        for (axis in 0..2) for (sign in listOf(-1f, 1f)) {
            val q = floatArrayOf(0f, 0f, 0f, 0.28f)
            q[axis] = sign * 0.96f
            val (x, y, z, w) = q
            val pose = floatArrayOf(
                1 - 2*(y*y + z*z), 2*(x*y + z*w), 2*(x*z - y*w), 0f,
                2*(x*y - z*w), 1 - 2*(x*x + z*z), 2*(y*z + x*w), 0f,
                2*(x*z + y*w), 2*(y*z - x*w), 1 - 2*(x*x + y*y), 0f,
                0f, 0f, 0f, 1f,
            )
            for (n in 0..11) pose[n] *= scale[n / 4]
            frames.accept(Frame(++time, scores, pose))
            // q and -q encode the same turn.
            val direction = if (head[3] < 0f) -1 else 1
            check(q.indices.all { abs(head[it] * direction - q[it]) < 0.00001f }) {
                "Expected ${q.contentToString()} up to sign, got ${head.contentToString()}"
            }
            pose[4] = Float.NaN
            frames.accept(Frame(++time, scores, pose))
            check(head.contentEquals(floatArrayOf(0f, 0f, 0f, 1f)))
        }
    }
    frames.close()
}

fun main(args: Array<String>) {
    val swift = File(args.single()).readText()
        .substringAfter("locations:").substringAfter("= [").substringBefore("]")
    val names = Regex("""\.(\w+)""").findAll(swift).map { it.groupValues[1] }.toList()
    check(names.size == 52 && names.last() == "tongueOut")
    val scores = names.dropLast(1).mapIndexed { i, name -> Category.create(i / 64f, i, name, "") }
    checkTurns(scores)
    val neutral = Category.create(1f, 0, "_neutral", "")
    val yaw = floatArrayOf(
        0f, 0f, -1f, 0f,
        0f, 1f, 0f, 0f,
        1f, 0f, 0f, 0f,
        2f, 3f, 4f, 1f,
    )
    val samples = mutableListOf<Pair<Double, FloatArray?>>()
    val frames = AvatarFrames { time, values -> samples.add(time to values?.copyOf()) }
    repeat(60) { frames.accept(Frame(1000L + it * 17, scores.reversed() + neutral, yaw)) }
    check(samples.size == 60 && samples.first().first == 1.0)
    for ((_, sample) in samples) {
        val v = checkNotNull(sample)
        check(v.size == 64 && v[51] == 0f)
        scores.forEachIndexed { i, score -> check(v[i] == score.score()) { names[i] } }
        check(abs(v[53] - 0.707107f) < 0.00001f && v[55] == v[53])
        check(v[59] == 1f && v[63] == 1f)
    }
    val blink = listOf(
        Category.create(2f, 0, "eyeBlinkLeft", ""),
        Category.create(Float.NaN, 1, "eyeBlinkRight", ""),
        Category.create(1f, 2, "jawOpen", ""),
    )
    frames.accept(Frame(2100, blink, FloatArray(16) { Float.NaN }))
    frames.accept(2100) { error("duplicate timestamp reached the detector") }
    frames.accept(2000) { error("older timestamp reached the detector") }
    val v = samples.last().second!!
    check(v[8] == 1f && v[9] == 0f && v[24] == 1f && v[55] == 1f)
    repeat(2) { frames.accept(Frame(2200L + it, emptyList(), yaw)) }
    check(samples.size == 62 && samples.last().second == null)
    val halfTurn = FloatArray(16)
    halfTurn[0] = -1f
    halfTurn[5] = 1f
    halfTurn[10] = -1f
    frames.accept(Frame(2300, scores, halfTurn))
    check(samples.last().second!![53] == 1f)
    frames.close()
    frames.accept(2400) { error("detector ran after close") }
    check(samples.size == 64 && samples.last().second == null)
}
