package exact.android

internal const val LIST_TRANSITIONS = true

private object ListNative {
    @JvmStatic external fun observe(
        handle: Long, node: Long, text: String, curve: Int, duration: Double, delay: Double,
        p1: Double, p2: Double, p3: Double, p4: Double, now: Double,
    ): Boolean
}

internal fun setList(handle: Long, key: Long, list: ListMotion, now: Double, animate: Boolean) {
    val t = list.timing.takeIf { animate }
    check(ListNative.observe(handle, key, list.functions, t?.curve ?: -1,
        t?.duration?.toDouble() ?: 0.0, t?.delay?.toDouble() ?: 0.0, t?.p1?.toDouble() ?: 0.0,
        t?.p2?.toDouble() ?: 0.0, t?.p3?.toDouble() ?: 0.0, t?.p4?.toDouble() ?: 0.0, now))
}
