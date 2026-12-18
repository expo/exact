@file:Suppress("UNUSED_PARAMETER")

package exact.android.images

typealias ImageTarget = Any
typealias ImageEventHost = Any
internal typealias FlightTargets = Any

internal fun ImageStore.syncTargets() = false
internal fun ImageStore.flushTargets() {}
internal fun ImageStore.watch(spec: ImageDemandSpec) {}
internal fun ImageStore.reportCached(spec: ImageDemandSpec?, loaded: Boolean) = false
internal fun ImageStore.finishFlight(flight: ImageStore.Flight) = false
internal fun ImageStore.Flight.listen(spec: ImageDemandSpec?, key: ImageCacheKey) {}
internal fun ImageStore.Flight.decoded(key: ImageCacheKey) {}
