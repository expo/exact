package exact.android

internal object FontWeightAxisTest {
    fun run() {
        fun axis(min: Int, max: Int, weight: Int) = ExactFontRegistry.weightAxisFor(min, max, weight)
        requireHybridEquals("'wght' 700", axis(100, 900, 700), "a variable face takes the requested weight")
        requireHybridEquals("'wght' 400", axis(100, 900, 400), "regular is set because the default can differ")
        requireHybridEquals("'wght' 700", axis(400, 700, 900), "a weight past the range stops at its end")
        requireHybridEquals(null, axis(400, 400, 700), "a face of one weight has no axis to set")
    }
}
