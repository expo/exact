package exact.android

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.os.Bundle
import android.util.DisplayMetrics
import android.util.SizeF
import android.widget.RemoteViews
import java.io.File

/** Stands in for the platform's text, which the JVM has not. */
internal class WidgetText(metrics: DisplayMetrics) {
    class Ink {
        fun measureText(text: String) = text.length * 20f
        fun getFontMetricsInt(out: Any?) = 40
    }
    val body = 16f
    fun paint(size: Float, weight: Int, family: Int, flags: Int, spacing: Float) = Ink()
}

internal fun widgetFace(id: Int, weight: Int) = "sans_serif_$weight"
internal fun widgetPicture(assets: android.content.Assets, item: WidgetItem, density: Float): Bitmap? = null

private const val WHITE = -1
private const val BLACK = -16777216

private fun box(link: String = "", light: Int = 0, dark: Int = 0, radius: String = "0", hidden: Int = 0) =
    listOf("0", "0", "100", "50", "$light", "$dark", "$hidden", "0", "A train", link, "", "0", radius) + List(12) { "" }

private fun text(text: String, kind: String = "text", instant: Double = 0.0) = box().take(13) +
    listOf(kind, text, "$instant", "20", "600", "0", "2", "$BLACK $WHITE", "2", "30", "0", "2")

private class Home(vararg sizes: SizeF) {
    val files: File = kotlin.io.path.createTempDirectory("exact-widgets").toFile()
    val context = Context(files)
    val laid = ArrayList<Pair<String, SizeF>>()
    var items = listOf<List<String>>()
    private val manager = AppWidgetManager(Bundle(ArrayList(sizes.toList())))

    fun show(): Map<SizeF, RemoteViews> {
        laid.clear()
        val lay = { _: ByteArray, props: String, size: SizeF, _: Double, _: WidgetText ->
            laid.add(props to size)
            items.flatten().toTypedArray()
        }
        WidgetViews(context, "a", "61", ComponentName(context, "exact.android.ExactWidget_61"), lay).show(manager, intArrayOf(1))
        return manager.shown.sizes
    }

    fun write(values: String?) = saveWidgetValues(context, 1) { _, names ->
        check(names == "next\u0000trains")
        values
    }
}

private val SMALL = SizeF(150f, 150f)
private val WIDE = SizeF(320f, 150f)

private fun values() {
    val home = Home(SMALL, WIDE)
    home.items = listOf(box(light = WHITE, dark = BLACK), text("Oslo"))
    val before = home.show().getValue(SMALL)
    check(home.laid.isEmpty() && before.children.single().set["text"] == listOf("Trains"))

    home.write(null)
    check(home.context.sent.isEmpty())
    val later = System.currentTimeMillis() + 3_600_000L
    home.write("0 [\"first\"]\n$later [\"later\"]\n")
    check(home.context.sent == listOf("exact.android.ExactWidget_61"))
    val shown = home.show()
    check(home.laid == listOf("[\"first\"]" to SizeF(118f, 118f), "[\"first\"]" to SizeF(288f, 118f)))
    check(home.context.alarms.at == later)
    val view = shown.getValue(WIDE)
    check(view.set["setBackgroundColor"] == listOf(WHITE, BLACK))
    val label = view.children.single()
    check(label.layout == "exact_widget_text" && label.set["text"] == listOf("Oslo"))
    check(label.set["setTextColor"] == listOf(BLACK, WHITE) && label.set["setLineHeight"] == listOf(60))
    // Half of the leading is above the text, which Android adds below it.
    check(label.set["margin1"] == listOf(5f))

    home.write("0 [\"first\"]\n$later [\"later\"]\n")
    check(home.context.sent.size == 1)
    home.write("0 [\"second\"]\n")
    check(home.context.sent.size == 2)
    home.show()
    check(home.laid.all { it.first == "[\"second\"]" } && home.context.alarms.at == null)
    // The app's last answer stays when the next is too long.
    home.write("long")
    home.show()
    check(home.laid.size == 2 && home.laid.all { it.first == "[\"second\"]" })
    // An empty list clears the widget.
    home.write("")
    home.show()
    check(home.laid.isEmpty())
}

private fun taps() {
    val home = Home(SMALL, WIDE)
    home.items = listOf(box(), box("/trains/7"), text("Seven"), box("/trains/8"))
    home.write("0 []\n")
    val shown = home.show()
    val small = shown.getValue(SMALL)
    check(small.opens!!.intent.route == "https://localhost/trains/7")
    check(small.opens!!.intent.activity == "exact.android.ExactActivity") { "a tap needs a launcher entry" }
    check(small.children.none { it.opens != null })
    val wide = shown.getValue(WIDE)
    check(wide.opens!!.intent.route == null)
    val targets = wide.children.filter { it.opens != null }
    check(targets.map { it.opens!!.intent.route } == listOf("https://localhost/trains/7", "https://localhost/trains/8"))
    check(targets[0].set["name"] == listOf("A train"))
}

private fun times() {
    val home = Home(WIDE)
    val end = System.currentTimeMillis() + 90_000.0
    home.items = listOf(box(), text("1:30", "countdown", end), text("0:00", "countdown", 1.0), box(light = WHITE, radius = "8", hidden = 1))
    home.write("0 []\n")
    val (clock, ended, hidden) = home.show().getValue(WIDE).children
    check(clock.layout == "exact_widget_clock_sans_serif_600" && clock.set["down"] == listOf(true))
    check(clock.set["base"]!![0] as Long in 93_000L..95_000L)
    check(home.context.alarms.at in end.toLong()..end.toLong() + 1)
    check(ended.set["text"] == listOf("0:00"))
    check(hidden.layout == "exact_widget_hidden" && hidden.children.single().set["radius"] == listOf(8f))
}

/** A file that cannot be read leaves the app's name, and no exception ends the app's process. */
private fun unreadable() {
    val home = Home(SMALL)
    home.items = listOf(box(), text("Oslo"))
    fun name() = home.show().getValue(SMALL).children.single().set["text"]
    home.write("0 []\n")
    check(name() == listOf("Oslo"))
    home.context.assets.broken = true
    check(name() == listOf("Trains") && home.laid.isEmpty())
    home.context.assets.broken = false
    check(name() == listOf("Oslo"))
    val saved = widgetFile(home.context, "a")
    check(saved.delete() && saved.mkdir())
    check(name() == listOf("Trains") && home.laid.isEmpty())
}

private class Provider : ExactWidget("a", "61")

private fun removed() {
    val home = Home(SMALL)
    home.write("0 []\n${System.currentTimeMillis() + 3_600_000L} []\n")
    home.show()
    check(home.context.alarms.at != null)
    // `getInstance` gives a launcher without this widget.
    Provider().onReceive(home.context, Intent())
    check(home.context.alarms.at == null)
}

fun main() {
    values()
    unreadable()
    removed()
    taps()
    times()
    println("WidgetsTest passed")
}
