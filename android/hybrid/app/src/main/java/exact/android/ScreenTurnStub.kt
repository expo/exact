@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER", "UnusedReceiverParameter")
package exact.android

import android.app.Activity

internal const val SCREEN_TURN = false
internal typealias TurnSample = Any

internal inline fun WindowSample.readTurn(activity: Activity, last: WindowSample?) = Unit
internal inline fun WindowSample.turnedFrom(last: WindowSample) = false
internal inline fun WindowSample.sendTurn(handle: Long) = Unit
internal inline fun ExactWindowInsets.watchTurn(activity: Activity) = Unit
