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
    val laid = ArrayList<Pair<String?, SizeF>>()
    var chosen: String? = null
    var items = listOf<List<String>>()
    private val manager = AppWidgetManager(Bundle(ArrayList(sizes.toList())))

    fun show(id: Int = 1): Map<SizeF, RemoteViews> {
        laid.clear()
        val lay = { _: ByteArray, props: String?, choices: String?, size: SizeF, _: Double, _: WidgetText ->
            laid.add(props to size)
            chosen = choices
            items.flatten().toTypedArray()
        }
        WidgetViews(context, "a", "61", ComponentName(context, "exact.android.ExactWidget_61"), lay).show(manager, intArrayOf(id))
        return manager.shown.sizes
    }

    fun write(values: String?) = saveWidgetValues(context, 1) { _, names -> values.takeIf { names == "next\u0000trains" } }

    fun offer(countries: String, cities: String) =
        saveWidgetValues(context, 1) { _, names -> mapOf("countries" to countries, "cities" to cities)[names] }

    fun choose(id: Int, vararg choices: Pair<String, String>) = check(saveChoices(context, "a", id, mapOf(*choices)))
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
    val saved = widgetFile(home.context, "a.values")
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

private const val NORWAY = """{"id":"no","title":"Norway"}"""
private const val OSLO = """{"id":"oslo","title":"Oslo","within":"no"}"""
private const val PARIS = """{"id":"paris","title":"Paris","within":"fr"}"""

/** The names and values that the component reads. */
private fun read(vararg parts: String) = parts.joinToString("\u0000")

private fun choices() {
    val home = Home(SMALL)
    home.items = listOf(box(), text("Oslo"))
    home.write("0 [\"first\"]\n")
    home.offer("[$NORWAY]", "[$OSLO,$PARIS]")
    check(home.context.sent.size == 2)
    home.show()
    check(home.chosen == "" && home.laid.single().first == "[\"first\"]")
    home.choose(1, "land" to "no", "city" to "oslo", "unit" to "f")
    home.choose(2, "city" to "paris", "unit" to "kelvin")
    repeat(2) {
        home.show(1)
        check(home.chosen == read("land", "no", "city", "oslo", "unit", "f"))
        home.show(2)
        // This version of the app has no such unit.
        check(home.chosen == read("city", "paris"))
        home.write("0 [\"second\"]\n")
    }

    // Without its row the widget shows `preview`, and the next sign-in brings the choice back.
    home.offer("[$NORWAY]", "[$PARIS]")
    home.show(1)
    check(home.chosen == read("land", "no", "unit", "f") && home.laid.single().first == null)
    home.show(2)
    check(home.laid.single().first == "[\"second\"]")
    // A city that moved to another country is not in the chosen one.
    home.offer("[$NORWAY]", "[$PARIS,${OSLO.replace("no", "fr")}]")
    home.show(1)
    check(home.chosen == read("land", "no", "unit", "f") && home.laid.single().first != null)
    home.offer("[$NORWAY]", "[$OSLO,$PARIS]")
    home.show(1)
    check(home.chosen == read("land", "no", "city", "oslo", "unit", "f"))
}

/** The choices are gone with their widget, and follow one that a restored device numbers again. */
private fun follows() {
    val home = Home(SMALL)
    home.choose(1, "unit" to "c")
    home.choose(2, "unit" to "f")
    val folder = widgetFile(home.context, "a.choices")
    Provider().onReceive(home.context, Intent(AppWidgetManager.ACTION_APPWIDGET_RESTORED)
        .putExtra(AppWidgetManager.EXTRA_APPWIDGET_OLD_IDS, 1, 2).putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, 2, 3))
    fun unit(id: Int) = savedChoices(home.context, "a", id)["unit"]
    check(listOf(unit(1), unit(2), unit(3)) == listOf(null, "c", "f"))
    Provider().onReceive(home.context, Intent(AppWidgetManager.ACTION_APPWIDGET_DELETED).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, 2))
    check(folder.list()!!.toList() == listOf("3") && unit(3) == "f")
}

private fun placed() {
    val home = Home(SMALL)
    val answers = ArrayList<List<String>>()
    fun read() = readPlacedWidgets(home.context, 1, 7) { _, now, kind, _, names, values ->
        check(now == 7L && kind == "a" && names == read("family", "land", "city", "unit"))
        answers.add(if (values.isEmpty()) emptyList() else values.split('\u0000').chunked(4).map { it.joinToString() })
        true
    }
    home.choose(1, "city" to "oslo")
    home.choose(2, "city" to "paris", "unit" to "f")
    home.context.home = AppWidgetManager(Bundle(null, mapOf("appWidgetMinWidth" to 300, "appWidgetMaxHeight" to 200)), intArrayOf(1, 2, 3, 4))
    check(read())
    // Two widgets without a choice are one placement.
    check(answers.single() == listOf("systemMedium, , oslo, c", "systemMedium, , paris, f", "systemMedium, , , c"))
    home.offer("[]", "[$PARIS]")
    home.context.home = AppWidgetManager(Bundle(null), intArrayOf(1))
    check(read() && answers.last() == listOf("systemSmall, , , c"))
    home.context.home = AppWidgetManager(Bundle(null))
    check(read() && answers.last().isEmpty())
}

fun main() {
    values()
    choices()
    follows()
    placed()
    unreadable()
    removed()
    taps()
    times()
    println("WidgetsTest passed")
}
