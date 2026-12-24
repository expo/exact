package exact.android

// All presenters must apply the scene before the owner acknowledges it (LLP 1247.000 D2).
internal inline fun publishAppliedScene(
    isPosOnly: Boolean,
    hasNativeViews: Boolean,
    hasFields: Boolean,
    hasCommands: Boolean,
    commitPlacement: () -> Unit,
    applyAuthoredScroll: () -> Unit,
    syncImages: () -> Unit,
    syncVideo: () -> Unit,
    syncGestures: () -> Unit,
    syncDialogs: () -> Unit,
    syncFields: () -> Unit,
    applyCommands: () -> Unit,
    registerSplashExit: () -> Unit,
    updateCanvas: () -> Unit,
    finishAndAcknowledge: () -> Unit,
) {
    if (!isPosOnly) {
        commitPlacement()
        applyAuthoredScroll()
    }
    syncImages()
    // The first video projection needs the same translation sample as the canvas.
    val syncPlain = !isPosOnly && !hasNativeViews
    if (syncPlain) syncGestures()
    syncVideo()
    if (syncPlain) syncDialogs()
    if (hasFields) syncFields()
    if (!isPosOnly && hasCommands) applyCommands()
    registerSplashExit()
    updateCanvas()
    finishAndAcknowledge()
}
