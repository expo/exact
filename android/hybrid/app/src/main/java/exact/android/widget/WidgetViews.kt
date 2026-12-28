package exact.android

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.text.SpannableString
import android.text.Spanned
import android.text.format.DateUtils
import android.text.style.StrikethroughSpan
import android.text.style.StyleSpan
import android.text.style.TextAppearanceSpan
import android.text.style.UnderlineSpan
import android.util.Log
import android.util.SizeF
import android.util.TypedValue.COMPLEX_UNIT_DIP
import android.view.Gravity
import android.widget.RemoteViews
import java.io.IOException
import java.util.TimeZone
import kotlin.math.ceil

/** The room between a widget's edge and what it draws, which `res/layout/exact_widget.xml` leaves. */
private const val INSET = 16f
/** A narrower widget is one target, as a small widget of an iPhone is. */
internal const val NARROW = 200f
/** The most sizes that one [RemoteViews] takes. */
private const val SIZES = 16

/**
 * Shows one entry of `widgets` in app.json (LLP 1126.000 D16). The build writes a class for each,
 * whose name comes from the kind: Android knows a placed widget by the class of its provider.
 * No code of the app runs here.
 */
abstract class ExactWidget(private val kind: String, private val slug: String) : AppWidgetProvider() {
    override fun onReceive(context: Context, intent: Intent) {
        if (WIDGET_CHOICES) followWidgets(context, kind, intent)
        val manager = AppWidgetManager.getInstance(context)
        val provider = ComponentName(context, javaClass)
        val ids = manager.getAppWidgetIds(provider)
        if (ids.isEmpty()) return again(context, provider, Double.POSITIVE_INFINITY)
        val pending = goAsync()
        Thread({
            try {
                WidgetViews(context, kind, slug, provider).show(manager, ids)
            } finally {
                pending.finish()
            }
        }, "ExactWidget").start()
    }
}

/** Shows the widgets again at `next`, or no more by an alarm if that is never. */
private fun again(context: Context, provider: ComponentName, next: Double) {
    val show = PendingIntent.getBroadcast(
        context, 0, Intent().setComponent(provider), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val alarms = context.getSystemService(AlarmManager::class.java)
    if (next.isFinite()) alarms.set(AlarmManager.RTC, ceil(next).toLong(), show) else alarms.cancel(show)
}

internal object WidgetNative {
    init {
        System.loadLibrary("exact_widget")
    }

    @JvmStatic external fun frame(
        plan: ByteArray, props: String?, choices: String?, width: Float, height: Float, font: Float,
        unixMs: Double, offset: Double, paper: WidgetText,
    ): Array<String>
}

/** One box of the settled frame, as `android/widget/src/lib.rs` writes it. */
internal class WidgetItem(private val fields: List<String>) {
    private fun number(at: Int) = fields[at].toFloat()
    val x get() = number(0)
    val y get() = number(1)
    val width get() = number(2)
    val height get() = number(3)
    val light get() = fields[4].toInt()
    val dark get() = fields[5].toInt()
    val hidden get() = fields[6] == "1"
    val heading get() = fields[7] == "1"
    val name get() = fields[8]
    val link get() = fields[9]
    val picture get() = fields[10]
    val fit get() = fields[11].toInt()
    val radius get() = number(12)
    val kind get() = fields[13]
    val text get() = fields[14]
    val instant get() = fields[15].toDouble()
    val size get() = number(16)
    val weight get() = fields[17].toInt()
    val family get() = fields[18].toInt()
    val flags get() = fields[19].toInt()
    val ink get() = fields[20].split(' ').map(String::toInt)
    val align get() = fields[21].toInt()
    val lineHeight get() = number(22)
    val spacing get() = number(23)
    val lines get() = fields[24].toInt()

    companion object {
        const val FIELDS = 25
    }
}

internal class WidgetEntry(val date: Double, val props: String)

/** The entries that the app saved, in the order of their dates. */
internal fun widgetEntries(text: String): List<WidgetEntry> = text.lines().mapNotNull { line ->
    val date = line.substringBefore(' ').toDoubleOrNull() ?: return@mapNotNull null
    WidgetEntry(date, line.substringAfter(' '))
}

internal class WidgetViews(
    private val context: Context, private val kind: String, private val slug: String,
    private val provider: ComponentName,
    private val lay: (ByteArray, String?, String?, SizeF, Double, WidgetText) -> Array<String> = { plan, props, choices, size, now, paper ->
        val offset = TimeZone.getDefault().getOffset(now.toLong()) / 60_000.0
        WidgetNative.frame(plan, props, choices, size.width, size.height, paper.body, now, offset, paper)
    },
) {
    private val metrics = context.resources.displayMetrics
    private val paper = WidgetText(metrics)
    private val now = System.currentTimeMillis().toDouble()
    /** When what the widget shows changes next without the app. */
    private var next = Double.POSITIVE_INFINITY

    private fun id(name: String, type: String) =
        context.resources.getIdentifier("exact_widget$name", type, context.packageName)

    private val content = id("_content", "id")
    private val view = id("_view", "id")

    private fun views(layout: String) = RemoteViews(context.packageName, id(layout, "layout"))

    fun show(manager: AppWidgetManager, ids: IntArray) {
        val saved = read { widgetFile(context, "$kind.values").run { if (exists()) readText() else "" } }
        val entries = widgetEntries(saved.orEmpty())
        val plan = read { context.assets.open("widgets/$slug.plan").use { it.readBytes() } }
        val due = entries.lastOrNull { it.date <= now }
        next = entries.firstOrNull { it.date > now }?.date ?: next
        for (id in ids) {
            val sizes = sizes(manager.getAppWidgetOptions(id))
            val chosen = if (WIDGET_CHOICES) widgetConfigurations[provider.className]?.selection(context, id) else null
            // The app has nothing for a row that is gone, so the widget shows `preview` without that choice.
            val gone = chosen?.gone == true
            val ready = plan.takeIf { gone || due != null }
            val props = if (gone) null else due?.props
            manager.updateAppWidget(id, RemoteViews(sizes.associateWith { draw(ready, props, chosen?.text, it) }))
        }
        again(context, provider, next)
    }

    private fun <T> read(file: () -> T): T? = try {
        file()
    } catch (error: IOException) {
        warn(error)
        null
    }

    private fun warn(error: Exception) = Log.w("Exact", "widget $kind: ${error.message}")

    @Suppress("DEPRECATION") // The typed getter needs API 33.
    private fun sizes(options: Bundle): List<SizeF> {
        val sizes = options.getParcelableArrayList<SizeF>(AppWidgetManager.OPTION_APPWIDGET_SIZES)
        if (!sizes.isNullOrEmpty()) return sizes.distinct().take(SIZES)
        // A launcher can leave them out. These two are the box in portrait.
        val width = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 0)
        val height = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 0)
        return listOf(SizeF(if (width > 0) width.toFloat() else 110f, if (height > 0) height.toFloat() else 110f))
    }

    /** Without a `plan` the widget shows the app's name, and without `props` the values of `preview`. */
    private fun draw(plan: ByteArray?, props: String?, choices: String?, size: SizeF): RemoteViews {
        val room = SizeF(maxOf(1f, size.width - 2 * INSET), maxOf(1f, size.height - 2 * INSET))
        val items = if (plan == null) null else {
            try {
                lay(plan, props, choices, room, now, paper).asList().chunked(WidgetItem.FIELDS).map(::WidgetItem)
            } catch (error: RuntimeException) {
                warn(error)
                null
            }
        }
        val views = views("")
        // The launcher applies an update to the views that it has, where `addView` appends.
        views.removeAllViews(content)
        val ground = items?.firstOrNull()?.takeIf { it.light ushr 24 or (it.dark ushr 24) != 0 }
        if (ground == null) {
            views.setColorAttr(android.R.id.background, "setBackgroundColor", android.R.attr.colorBackground)
        } else {
            views.setColorInt(android.R.id.background, "setBackgroundColor", ground.light, ground.dark)
        }
        val links = items.orEmpty().filter { it.link.isNotEmpty() }
        val small = size.width < NARROW
        views.setOnClickPendingIntent(android.R.id.background, open(if (small) links.firstOrNull()?.link else null))
        if (items == null) {
            val name = views("_name")
            name.setTextViewText(view, context.applicationInfo.loadLabel(context.packageManager))
            views.addView(content, name)
            return views
        }
        for (item in items) {
            if (item !== items.first() && item.light ushr 24 or (item.dark ushr 24) != 0) {
                val box = views("_box")
                box.setColorInt(view, "setBackgroundColor", item.light, item.dark)
                round(box, item)
                add(views, box, item)
            }
            if (item.picture.isNotEmpty()) picture(item)?.let { add(views, it, item) }
            if (item.text.isNotEmpty()) text(views, item)
        }
        if (!small) {
            for (item in links) {
                val target = views("_box")
                target.setContentDescription(view, item.name)
                target.setOnClickPendingIntent(view, open(item.link))
                add(views, target, item)
            }
        }
        return views
    }

    private fun add(
        views: RemoteViews, child: RemoteViews, item: WidgetItem,
        x: Float = item.x, y: Float = item.y, width: Float = item.width, height: Float? = item.height,
    ) {
        child.setViewLayoutMargin(view, RemoteViews.MARGIN_LEFT, x, COMPLEX_UNIT_DIP)
        child.setViewLayoutMargin(view, RemoteViews.MARGIN_TOP, y, COMPLEX_UNIT_DIP)
        child.setViewLayoutWidth(view, width, COMPLEX_UNIT_DIP)
        if (height != null) child.setViewLayoutHeight(view, height, COMPLEX_UNIT_DIP)
        if (!item.hidden) return views.addView(content, child)
        val silent = views("_hidden")
        silent.addView(view, child)
        views.addView(content, silent)
    }

    private fun picture(item: WidgetItem): RemoteViews? {
        val bitmap = widgetPicture(context.assets, item, metrics.density) ?: return null
        val views = views("_picture")
        views.setImageViewBitmap(view, bitmap)
        views.setContentDescription(view, item.name)
        round(views, item)
        return views
    }

    private fun round(views: RemoteViews, item: WidgetItem) {
        if (item.radius <= 0) return
        views.setViewOutlinePreferredRadius(view, item.radius, COMPLEX_UNIT_DIP)
        views.setBoolean(view, "setClipToOutline", true)
    }

    private fun text(views: RemoteViews, item: WidgetItem) {
        val paint = paper.paint(item.size, item.weight, item.family, item.flags, item.spacing)
        val face = widgetFace(item.family, item.weight)
        var (x, width) = item.x to item.width
        val left = item.instant - now
        val ticks = item.kind == "timer" || item.kind == "countdown" && left > 0
        val child = if (ticks) {
            val clock = views("_clock_$face")
            val countdown = item.kind == "countdown"
            clock.setChronometerCountDown(view, countdown)
            clock.setChronometer(view, SystemClock.elapsedRealtime() + left.toLong(), null, true)
            if (countdown) next = minOf(next, item.instant)
            // The system writes one digit more than the text that the layout measured.
            val shown = DateUtils.formatElapsedTime(kotlin.math.abs(left / 1000).toLong())
            val more = maxOf(0f, ceil(paint.measureText(shown)) / metrics.density - width)
            x -= more * item.align / 2
            width += more
            clock
        } else {
            val label = views(if (item.heading) "_heading" else "_text")
            // A countdown that has ended stays at zero.
            val text = SpannableString(if (item.kind == "countdown") "0:00" else item.text)
            val spans = listOfNotNull(
                TextAppearanceSpan(context, id("_$face", "style")),
                StyleSpan(android.graphics.Typeface.ITALIC).takeIf { item.flags and 1 != 0 },
                UnderlineSpan().takeIf { item.flags and 4 != 0 },
                StrikethroughSpan().takeIf { item.flags and 8 != 0 },
            )
            for (span in spans) text.setSpan(span, 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
            label.setTextViewText(view, text)
            label.setInt(view, "setMaxLines", if (item.lines == 0) Int.MAX_VALUE else item.lines)
            label
        }
        if (item.name.isNotEmpty() && item.name != item.text) child.setContentDescription(view, item.name)
        child.setTextViewTextSize(view, COMPLEX_UNIT_DIP, item.size)
        child.setColorInt(view, "setTextColor", item.ink[0], item.ink[1])
        val side = intArrayOf(Gravity.LEFT, Gravity.CENTER_HORIZONTAL, Gravity.RIGHT)[item.align]
        child.setInt(view, "setGravity", side or Gravity.TOP)
        child.setFloat(view, "setLetterSpacing", item.spacing / item.size)
        if (item.flags and 2 != 0) child.setString(view, "setFontFeatureSettings", "tnum")
        var y = item.y
        if (item.lineHeight > 0) {
            child.setInt(view, "setLineHeight", Math.round(item.lineHeight * metrics.density))
            // Android adds all the leading below a line, and CSS half of it above.
            y += (item.lineHeight - paint.getFontMetricsInt(null) / metrics.density) / 2
        }
        add(views, child, item, x, y, width, null)
    }

    /** A route arrives in the app as a link does. */
    private fun open(route: String?): PendingIntent {
        val open = checkNotNull(context.packageManager.getLaunchIntentForPackage(context.packageName))
        if (!route.isNullOrEmpty()) open.setAction(Intent.ACTION_VIEW).setData(Uri.parse("https://localhost$route"))
        // Reach the open activity instead of starting a second one above it.
        open.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        return PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    }
}
