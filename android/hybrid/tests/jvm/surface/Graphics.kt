package android.graphics

class Path

class Canvas {
    fun save() = if (empty) 1 else 0
    fun clipPath(path: Path) { empty = true }
    fun restoreToCount(save: Int) { empty = save == 1 }

    val isHardwareAccelerated = true
    val maximumBitmapWidth = 4096
    val maximumBitmapHeight = 4096
    var empty = false
    var pixels = emptyList<Int>()

    fun clipRect(l: Float, t: Float, r: Float, b: Float) {
        empty = empty || r <= l || b <= t
    }

    var scaleX = 1f
    var scaleY = 1f
    fun scale(x: Float, y: Float) {
        scaleX = x
        scaleY = y
    }
}
