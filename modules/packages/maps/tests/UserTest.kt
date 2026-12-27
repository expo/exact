package exact.modules.exact_maps

import android.content.Context
import android.content.res.Configuration
import android.graphics.Insets
import android.view.View
import android.view.Window
import android.view.WindowInsets
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Point
import org.maplibre.geojson.Polygon

fun main() {
    val context = Context()
    val sent = mutableListOf<String>()
    val events = ExactNativeEvents({ _, text -> sent += text }, { _, _, _ -> })
    val module = exactModule(ExactModuleContext(context))
    val camera = mapOf("center" to """{"latitude":37.78,"longitude":-122.42}""", "zoom" to "12")
    fun position(longitude: Double, extra: String = "") =
        camera + ("users" to """[{"center":{"latitude":37.78,"longitude":$longitude}$extra}]""")
    val map = module.views.getValue("Map").create(module, position(-122.42), events)
    val frame = map.view as Frame
    Window.root = View(context).apply { width = 800; height = 1600 }
    Window.insets = WindowInsets(Insets.NONE, Insets.NONE)
    frame.width = 800
    frame.height = 640
    frame.attach()
    frame.onVisibilityAggregated(true)
    Window.draw()
    val library = MapView.all.single()
    library.ready!!.onMapReady(library.map)
    val style = Style()
    library.load(style)
    val source = style.sources.single() as GeoJsonSource
    val label = frame.children.single { it.contentDescription == "My location" }
    val x = label.translationX
    val moves = library.map.moved
    check(source.features.size == 1)
    map.setProps(position(-122.42, ""","accuracy":0,"heading":360"""))
    check(source.features.single().getNumberProperty("heading").toInt() == 360)
    val east = position(-122.40, ""","accuracy":400,"heading":90""")
    map.setProps(east)
    check(label.translationX > x + 200 && library.map.moved == moves) { "position did not move independently" }
    val ring = (source.features.first().geometry() as Polygon).coordinates().single()
    check(ring.first() == ring.last() && kotlin.math.abs(ring.first().latitude() - 37.783597) < 0.00001)
    val dot = source.features.last()
    check((dot.geometry() as Point).longitude() == -122.40 && dot.getNumberProperty("heading").toInt() == 90)
    check(style.images.values.single().said == "240.0 60.0")
    val writes = source.writes
    map.setProps(east)
    check(source.writes == writes)
    for (bad in listOf("accuracy" to "-1", "accuracy" to "null", "accuracy" to "1e400", "heading" to "-1", "heading" to "361", "heading" to "null")) {
        sent.clear()
        map.setProps(position(-122.43, ""","${bad.first}":${bad.second}""") + ("zoom" to "8"))
        check(sent.singleOrNull()?.contains(bad.first) == true && source.writes == writes && library.map.moved == moves) {
            "invalid position changed the map: $bad"
        }
    }
    fun accuracy(latitude: Double, longitude: Double, meters: Double): List<Point> {
        val user = """{"center":{"latitude":$latitude,"longitude":$longitude},"accuracy":$meters}"""
        map.setProps(camera + ("users" to "[$user]"))
        val points = (source.features.first().geometry() as Polygon).coordinates().single()
        check(points.first() == points.last() && points.all { it.latitude().isFinite() && it.longitude().isFinite() })
        return points
    }
    accuracy(89.9926, 0.0, 822.8435937285961)
    for (sign in listOf(-1, 1)) {
        val polar = accuracy(sign * 84.0, 0.0, 900000.0)
        for (x in listOf(-180.0, 180.0)) check(Point.fromLngLat(x, sign * 90.0) in polar)
        val xs = accuracy(0.0, sign * 179.999, 400.0).map { it.longitude() }
        check(xs.max() - xs.min() < 0.01)
    }
    check(accuracy(0.0, 0.0, 22000000.0).size == 5)
    val light = style.layers.last().properties["circle-color"]
    context.callbacks.forEach { it.onConfigurationChanged(Configuration(32)) }
    check(style.layers.last().properties["circle-color"] != light)
    val next = Style()
    library.load(next)
    check(next.layers.size == 3 && next.images.size == 1)
    map.setProps(camera)
    check(next.layers.isEmpty() && next.sources.isEmpty() && label !in frame.children)
    map.destroy()
    check(context.callbacks.isEmpty())
    println("passed")
}
