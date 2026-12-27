package android.content.res

import android.util.DisplayMetrics
import java.io.ByteArrayInputStream
import java.io.FileNotFoundException
import java.io.InputStream

class Configuration(@JvmField var uiMode: Int) {
    companion object {
        const val UI_MODE_NIGHT_MASK = 48
        const val UI_MODE_NIGHT_YES = 32
    }
}

class Resources {
    val displayMetrics = DisplayMetrics()
    val configuration = Configuration(16)
}

/** The files of an app. The bytes of a picture are its width and height. */
class AssetManager {
    companion object { val texts = mutableMapOf<String, String>() }

    private val names = listOf("shop", "on").map { "app_assets/$it" + "@2x.png" }
    fun open(name: String): InputStream =
        texts[name]?.byteInputStream() ?: if (name in names) ByteArrayInputStream(byteArrayOf(80, 120)) else throw FileNotFoundException(name)
}
