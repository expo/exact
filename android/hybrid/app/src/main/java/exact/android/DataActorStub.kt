@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")
package exact.android

import android.content.Context
import java.net.InetSocketAddress

internal const val DATA_ACTOR = false

internal inline fun installDataActor(handle: Long, context: Context, waker: AuthFenceWaker, nowMs: Long) {}

internal inline fun wakeDataActor(handle: Long, nowMs: Long): Boolean = false

internal inline fun actorAddresses(
    poolCtx: Long,
    url: String,
    hold: () -> Boolean,
    release: () -> Unit,
): List<InetSocketAddress> = emptyList()
