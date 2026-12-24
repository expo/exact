package exact.android

// What the activity asks of the session on its owner thread, and how the edit of a field is settled.

internal fun ExactActivity.dispatchHttp(
    id: Long,
    method: String,
    url: String,
    headers: List<Pair<String, String>>,
    body: ByteArray,
) {
    val scheduleOnOwner: (() -> Unit) -> Unit = { task ->
        owner.execute {
            if (sessionHandle == 0L) httpCoordinator.tracker.clear() else task()
        }
    }
    val preloaded = preloadCache.take(method, url, headers, body)
    val priority = if (method.equals("GET", true) || method.equals("HEAD", true)) {
        HTTP_PRIORITY_NORMAL
    } else {
        HTTP_PRIORITY_HIGH
    }
    httpCoordinator.dispatch(
        id = id,
        method = method,
        url = preloadCache.rewriteOrigin(url),
        headers = headers,
        body = body,
        maxBytes = API_BODY_CEILING_BYTES,
        priority = priority,
        scheduleOwner = scheduleOnOwner,
        preload = preloaded,
        onAfterReply = { drainOwner() },
    )
}

internal fun ExactActivity.settleField(
    h: Long,
    rev: Long,
    nodeId: Int,
    gen: Int,
    accepted: Boolean,
    onSettled: FieldSettlement,
) {
    val withheld = h != 0L && drainOwner() == DrainOutcome.WITHHELD
    val targetSeq = if (withheld) Native.inFlightSeq(h) + 1L else 0L
    val queued = h != 0L && try {
        Native.fieldEditQueued(h, rev, nodeId, gen)
    } catch (_: UnsatisfiedLinkError) {
        false
    }
    postOwnerResult(fieldResults.Result(targetSeq, gen, accepted, queued, onSettled))
}

internal fun ExactActivity.deliverReuseUrl(url: String) {
    owner.execute {
        val h = sessionHandle
        if (h != 0L) {
            try {
                Native.open(h, url, nowMs())
                drainOwner()
            } catch (_: UnsatisfiedLinkError) {
            }
        }
    }
}

internal fun ExactActivity.syncAuthFenceAsync() {
    owner.execute {
        val h = sessionHandle
        if (h != 0L) {
            try {
                if (Native.syncAuthFence(h)) {
                    drainOwner()
                }
            } catch (_: UnsatisfiedLinkError) {
            }
        }
    }
}
