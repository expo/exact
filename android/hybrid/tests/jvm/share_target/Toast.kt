package android.widget

class Toast {
    companion object {
        const val LENGTH_LONG = 1
        var shown = 0

        fun makeText(from: android.app.Activity, text: String, length: Int): Toast {
            check(text.isNotEmpty() && length == LENGTH_LONG)
            return Toast()
        }
    }

    fun show() {
        shown++
    }
}
