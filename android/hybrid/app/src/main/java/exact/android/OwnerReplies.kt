package exact.android

import exact.android.images.SOURCE_PICTURES
import exact.android.images.readPicture

/** Take the answers of workers, and a sign-out or a saved setting of other windows. */
internal fun ExactActivity.wakeSession(h: Long): Boolean {
    val answered = APP_HTTP && wakeAppHttp(h, nowMs())
    val coded = APP_CODE && wakeAppCode(h, nowMs())
    return (if (RUST_SOURCES) wake(h, nowMs()) else Native.syncAuthFence(h, nowMs())) || answered || coded
}

internal fun ExactActivity.syncAuthFenceAsync() {
    owner.execute {
        val h = sessionHandle
        if (h != 0L) {
            try {
                val changed = wakeSession(h)
                if (changed) drainOwner()
            } catch (_: UnsatisfiedLinkError) {
            }
        }
    }
}

internal fun ExactActivity.resizeSession(h: Long) {
    val z = sized
    if (DISPLAY_CORNER) windowInsets.sendCorner(h, nowMs())
    if (SCREEN_TURN) z.sendTurn(h)
    val bottom = Native.resizeWindow(
        h, z.width, z.height, z.font, z.top, z.right, z.bottom, z.left, z.keyboard, nowMs(),
    )
    if (inSafeArea && bottom.isFinite()) postOwnerResult { scene.keyboardMotion.pad(z, bottom, ::padSafeArea) }
}

// Whether the plan moved between cover and the safe area; if so the session is resized
// and the root padded or unpadded to match, and the caller drains the new revision.
internal fun ExactActivity.syncViewportFit(h: Long): Boolean {
    val safe = !Native.viewportCover(h)
    if (safe == inSafeArea) return false
    inSafeArea = safe
    resizeSession(h)
    if (!safe) postOwnerResult {
        scene.keyboardMotion.unpad()
        windowInsets.unpad(rootLayout)
    }
    return true
}

internal fun ExactActivity.padSafeArea(sample: WindowSample) {
    windowInsets.pad(rootLayout, sample, themeState.safeAreaArgb(darkMode))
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

internal fun ExactActivity.dispatchSettledWaiters(ready: ArrayList<() -> Unit>) {
    if (ready.isEmpty()) return
    postOwnerResult {
        if (activityDestroyed) return@postOwnerResult
        for (i in 0 until ready.size) {
            ready[i]()
        }
    }
}

internal fun ExactActivity.drainOwnerAndNotifyUi(onUiSettled: () -> Unit) {
    val h = sessionHandle
    val outcome = if (h != 0L) drainOwner() else DrainOutcome.IDLE
    val curInFlight = if (h != 0L) Native.inFlightSeq(h) else 0L
    if (outcome == DrainOutcome.IDLE && curInFlight == 0L) {
        postOwnerResult {
            if (!activityDestroyed) onUiSettled()
        }
    } else {
        val targetSeq = if (outcome == DrainOutcome.DELTA) curInFlight else maxOf(curInFlight, lastIssuedFlightSeq) + 1L
        val list = ownerSettleWaiters ?: ArrayList<OwnerSettleWaiter>(2).also { ownerSettleWaiters = it }
        list.add(OwnerSettleWaiter(targetSeq, followUpAllowed = true, action = onUiSettled))
    }
}

internal fun ExactActivity.dispatchHttp(r: DecodedHttpRequest) {
    val scheduleOnOwner: (() -> Unit) -> Unit = { task ->
        owner.execute {
            if (sessionHandle == 0L) httpCoordinator.tracker.clear() else task()
        }
    }
    fun refuse() {
        Native.failHttp(sessionHandle, r.id, HTTP_FAIL_REFUSED,
            "Sign in and check the API origin in auth.resource", nowMs())
        scheduleOnOwner { drainOwner() }
    }
    // A marker left after the session checked its seal belongs to an earlier login.
    if (EXACT_LOCAL_CALLS && r.headers.any { '\u0001' in it.second || "{secret:" in it.second }) return refuse()
    val url = preloadCache.rewriteOrigin(r.url)
    val needsBearer = EXACT_LOCAL_CALLS && r.headers.any { it.second.startsWith('\u0000') }
    val picture = SOURCE_PICTURES && r.picture
    val preloaded = if (picture || needsBearer) null else preloadCache.take(r.method, r.url, r.headers, r.body)
    val priority = if (r.method.equals("GET", true) || r.method.equals("HEAD", true)) {
        HTTP_PRIORITY_NORMAL
    } else {
        HTTP_PRIORITY_HIGH
    }
    val read = if (SOURCE_PICTURES && picture) readPicture(r.id) else null
    fun send(headers: List<Pair<String, String>>, receive: ((HttpReply, (HttpReply) -> Unit) -> Unit)?) {
        httpCoordinator.dispatch(
            id = r.id,
            method = r.method,
            url = url,
            headers = headers,
            body = r.body,
            maxBytes = if (picture) IMAGE_BODY_CEILING_BYTES else API_BODY_CEILING_BYTES,
            priority = priority,
            limitMs = r.limitMs,
            scheduleOwner = scheduleOnOwner,
            preload = preloaded,
            onAfterReply = { drainOwner() },
            read = receive,
        )
    }
    if (!needsBearer) return send(r.headers, read)
    val (key, value) = r.headers.singleOrNull { it.second.startsWith('\u0000') } ?: return refuse()
    if (!key.equals("Authorization", true)) return refuse()
    val grant = localCalls?.authorization(value.substring(1), url) ?: return refuse()
    fun headers(bearer: String) = r.headers.map {
        if (it.second == value) key to bearer else it
    }
    fun renew() {
        grant.refresh { signedOut ->
            scheduleOnOwner {
                if (signedOut) {
                    localCalls?.signedOut(sessionHandle, nowMs())
                    drainOwner()
                }
                if (httpCoordinator.tracker.complete(r.id)) {
                    val next = grant.value()
                    if (next == null) refuse() else send(headers(next), read)
                }
            }
        }
    }
    val bearer = grant.value()
    if (bearer == null) {
        httpCoordinator.tracker.register(r.id)
        renew()
    } else if (priority == HTTP_PRIORITY_NORMAL) {
        send(headers(bearer)) { reply, give ->
            if (reply.status == 401) scheduleOnOwner {
                if (httpCoordinator.tracker.complete(r.id)) {
                    httpCoordinator.tracker.register(r.id)
                    renew()
                }
            } else if (read != null) read(reply, give) else give(reply)
        }
    } else {
        send(headers(bearer), read)
    }
}
