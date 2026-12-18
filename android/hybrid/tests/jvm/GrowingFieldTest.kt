package exact.android

import java.nio.ByteBuffer
import java.nio.ByteOrder

internal fun testGrowingFieldSizingAndExfiTail() {
    val editor = SceneNode(1)
    val faces = mutableListOf<Long>()
    var previous = typefaceKey(0, 400, false)
    for (weight in listOf(700, 400, 400)) {
        editor.fontWeight = weight
        previous = editor.syncFieldTypeface(previous) { family, w, italic ->
            faces.add(typefaceKey(family, w, italic))
        }
    }
    requireHybridEquals(
        listOf(typefaceKey(0, 700, false), typefaceKey(0, 400, false)),
        faces,
        "a reused field restores regular type before measuring line spacing",
    )

    requireHybridEquals(true, EXACT_FIELD_SIZING_ENABLED, "full build enables growing fields")

    // 1. Scroll enablement: single line and 1px rounding fit without scroll; overflow above 1px enables scroll;
    //    shrink clamps scrollY while capped and clears scrollY to 0 when back within bounds.
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = false, clampedScrollY = 0),
        decideGrowingScroll(contentHeightPx = 60, viewHeightPx = 84, paddingTopPx = 12, paddingBottomPx = 12, currentScrollY = 0),
        "single/fit growing field disables vertical scroll",
    )
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = false, clampedScrollY = 0),
        decideGrowingScroll(contentHeightPx = 61, viewHeightPx = 84, paddingTopPx = 12, paddingBottomPx = 12, currentScrollY = 5),
        "1px rounding tolerance keeps scroll off and clears residual offset",
    )
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = true, clampedScrollY = 20),
        decideGrowingScroll(contentHeightPx = 160, viewHeightPx = 120, paddingTopPx = 12, paddingBottomPx = 12, currentScrollY = 20),
        "capped max-height overflow enables internal scroll",
    )
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = true, clampedScrollY = 14),
        decideGrowingScroll(contentHeightPx = 110, viewHeightPx = 120, paddingTopPx = 12, paddingBottomPx = 12, currentScrollY = 48),
        "partial shrink while capped clamps scrollY to remaining overflow",
    )
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = false, clampedScrollY = 0),
        decideGrowingScroll(contentHeightPx = 40, viewHeightPx = 64, paddingTopPx = 12, paddingBottomPx = 12, currentScrollY = 64),
        "clear/send back to single line disables scroll and clears scrollY",
    )
    // Tight line-height below natural font height (font-size=16, line-height=16px at 420dpi -> 42px/line,
    // natural ~49px): DynamicLayout skips the negative spacing add on the last line so 3 uncapped lines
    // report 133px inside a 126px inner box; uncapped must NOT enable internal scroll, while 4 lines
    // capped at 3 lines (175px) must enable scroll and allow reaching the bottom (49px).
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = false, clampedScrollY = 0),
        decideGrowingScroll(
            contentHeightPx = 133,
            viewHeightPx = 150,
            paddingTopPx = 12,
            paddingBottomPx = 12,
            currentScrollY = 7,
            lineCount = 3,
            explicitLineHeightPx = 42f,
        ),
        "tight line-height below natural font height does not scroll when uncapped",
    )
    requireHybridEquals(
        GrowingScrollDecision(allowVerticalScroll = true, clampedScrollY = 49),
        decideGrowingScroll(
            contentHeightPx = 175,
            viewHeightPx = 150,
            paddingTopPx = 12,
            paddingBottomPx = 12,
            currentScrollY = 80,
            lineCount = 4,
            explicitLineHeightPx = 42f,
        ),
        "tight line-height capped by max-height enables scroll and reaches DynamicLayout bottom",
    )

    // TextView metric flags pinned to match TextMeasurer (no font padding, fallback line spacing, or elegant height).
    var fontPadding = true
    var fallbackSpacing = true
    var elegantHeight = true
    applyGrowingTextMetricFlags(
        setIncludeFontPadding = { fontPadding = it },
        setFallbackLineSpacing = { fallbackSpacing = it },
        setElegantTextHeight = { elegantHeight = it },
    )
    requireHybridEquals(
        listOf(false, false, false),
        listOf(fontPadding, fallbackSpacing, elegantHeight),
        "growing EditText disables font padding, fallback line spacing, and elegant text height",
    )

    // 2. Line-spacing and FieldInsets padding parity (matching TextMeasurer.measureLines).
    requireHybridEquals(
        12f,
        computeLineSpacingAddPx(lineHeightDp = 20f, density = 2f, ascentPx = -22f, descentPx = 6f),
        "explicit line-height delta matches StaticLayout line spacing",
    )
    requireHybridEquals(
        0f,
        computeLineSpacingAddPx(lineHeightDp = 0f, density = 2f, ascentPx = -22f, descentPx = 6f),
        "unset line-height resets line spacing delta to zero",
    )
    requireHybridEquals(
        42,
        resolveTightLineHeightPx(lineHeightDp = 16f, density = 2.625f, ascentPx = -39f, descentPx = 10.2f),
        "tight line-height below natural font height selects LineHeightSpan.Standard target px",
    )
    requireHybridEquals(
        0,
        resolveTightLineHeightPx(lineHeightDp = 20f, density = 2.625f, ascentPx = -39f, descentPx = 10.2f),
        "generous line-height keeps standard setLineSpacing path",
    )
    requireHybridEquals(
        0,
        resolveTightLineHeightPx(lineHeightDp = 0f, density = 2.625f, ascentPx = -39f, descentPx = 10.2f),
        "unset line-height keeps standard setLineSpacing path",
    )
    // Tight placeholder wrapping: applies LineHeightSpan.Standard(tightPx) when tight, stays no-op at
    // steady state, re-applies on hint/tightPx change or plain overwrite, and restores plain String on exit.
    class FakeSpannedHint(private val text: String, val tightPx: Int) : CharSequence by text {
        override fun toString(): String = text
    }
    val wrapHint: (String, Int) -> CharSequence = { text, px -> FakeSpannedHint(text, px) }
    requireHybridEquals(
        null,
        resolveGrowingHintUpdate("joggy gyp", true, 0, 0, null, "joggy gyp", false, wrapHint),
        "non-tight content-sized field leaves plain hint untouched",
    )
    val tight1 = resolveGrowingHintUpdate("joggy gyp", true, 42, 0, null, "joggy gyp", false, wrapHint)
    requireHybridEquals(true, tight1 is FakeSpannedHint && tight1.tightPx == 42 && tight1.toString() == "joggy gyp", "tight line-height wraps non-empty placeholder")
    requireHybridEquals(
        null,
        resolveGrowingHintUpdate("joggy gyp", true, 42, 42, "joggy gyp", tight1, true, wrapHint),
        "steady-state tight placeholder does not trigger redundant setHint",
    )
    val tightChanged = resolveGrowingHintUpdate("joggy gyp joggy gyp", true, 42, 42, "joggy gyp", "joggy gyp joggy gyp", false, wrapHint)
    requireHybridEquals(true, tightChanged is FakeSpannedHint && tightChanged.tightPx == 42 && tightChanged.toString() == "joggy gyp joggy gyp", "placeholder change while tight re-applies span")
    val tightResized = resolveGrowingHintUpdate("joggy gyp joggy gyp", true, 47, 42, "joggy gyp joggy gyp", tightChanged, true, wrapHint)
    requireHybridEquals(true, tightResized is FakeSpannedHint && tightResized.tightPx == 47 && tightResized.toString() == "joggy gyp joggy gyp", "tightPx change (16px -> 18px) updates hint span")
    val tightRewrapped = resolveGrowingHintUpdate("joggy gyp joggy gyp", true, 47, 47, "joggy gyp joggy gyp", "joggy gyp joggy gyp", false, wrapHint)
    requireHybridEquals(true, tightRewrapped is FakeSpannedHint && tightRewrapped.tightPx == 47, "plain hint overwrite while tight re-applies span")
    val leaveTight = resolveGrowingHintUpdate("joggy gyp joggy gyp", true, 0, 47, "joggy gyp joggy gyp", tightRewrapped, true, wrapHint)
    requireHybridEquals(true, leaveTight is String && leaveTight == "joggy gyp joggy gyp", "leaving tight line-height restores plain String hint")
    val exitContentSized = resolveGrowingHintUpdate("joggy gyp", false, 0, 42, "joggy gyp", tight1, true, wrapHint)
    requireHybridEquals(true, exitContentSized is String && exitContentSized == "joggy gyp", "exiting content-sizing restores plain String hint")
    requireHybridEquals(
        null,
        resolveGrowingHintUpdate("", true, 42, 0, null, "", false, wrapHint),
        "empty placeholder while tight does not wrap",
    )
    requireHybridEquals(
        "",
        resolveGrowingHintUpdate("", true, 42, 42, "joggy gyp", tight1, true, wrapHint),
        "clearing spanned placeholder while tight restores plain empty String",
    )
    requireHybridEquals(
        listOf(0, 0, 0, 0),
        resolveGrowingPaddingPx(null, 2f).toList(),
        "absent FieldInsets resolves to zero padding on all edges",
    )
    requireHybridEquals(
        listOf(16, 6, 14, 14),
        resolveGrowingPaddingPx(floatArrayOf(3f, 7f, 7f, 8f), 2f).toList(),
        "asymmetric FieldInsets map [top, right, bottom, left] dp to [left, top, right, bottom] px",
    )

    // 3. EXFI tail decoding: whole snapshot, incremental upsert/removal, and fail-closed rejection without mutating state.
    fun makeExfi(whole: Boolean, removals: IntArray, upserts: List<Pair<Int, FloatArray>>): ByteBuffer {
        val size = 4 + 1 + 4 + removals.size * 4 + 4 + upserts.size * 20
        val buf = ByteBuffer.allocate(size).order(ByteOrder.LITTLE_ENDIAN)
        buf.putInt(FIELD_INSETS_TAIL_MAGIC)
        buf.put(if (whole) 1.toByte() else 0.toByte())
        buf.putInt(removals.size)
        for (r in removals) buf.putInt(r)
        buf.putInt(upserts.size)
        for ((id, edges) in upserts) {
            buf.putInt(id)
            for (e in edges) buf.putFloat(e)
        }
        buf.flip()
        return buf
    }

    val scene = SceneState()
    growingFieldStateApplyTail(
        scene,
        makeExfi(whole = true, removals = intArrayOf(), upserts = listOf(10 to floatArrayOf(3f, 8f, 7f, 8f))),
    )
    requireHybridEquals(listOf(3f, 8f, 7f, 8f), fieldInsetsOf(scene, 10)?.toList(), "whole EXFI stores insets")

    // Incremental removal clears node 10 and inserts node 11.
    growingFieldStateApplyTail(
        scene,
        makeExfi(whole = false, removals = intArrayOf(10), upserts = listOf(11 to floatArrayOf(4f, 4f, 4f, 4f))),
    )
    requireHybridEquals(null, fieldInsetsOf(scene, 10), "incremental EXFI removes cleared node insets")
    requireHybridEquals(listOf(4f, 4f, 4f, 4f), fieldInsetsOf(scene, 11)?.toList(), "incremental EXFI upserts new node insets")

    // Malformed EXFI (negative edge) must throw fail-closed without mutating existing insets.
    val bad = makeExfi(whole = true, removals = intArrayOf(), upserts = listOf(11 to floatArrayOf(-1f, 0f, 0f, 0f)))
    requireThrows("negative EXFI edge") { growingFieldStateApplyTail(scene, bad) }
    requireHybridEquals(listOf(4f, 4f, 4f, 4f), fieldInsetsOf(scene, 11)?.toList(), "malformed EXFI preserves previous state")

    // Truncated EXFI must throw fail-closed without mutating existing insets.
    val trunc = ByteBuffer.allocate(10).order(ByteOrder.LITTLE_ENDIAN).apply {
        putInt(FIELD_INSETS_TAIL_MAGIC)
        put(1.toByte())
        putInt(0)
        flip()
    }
    requireThrows("truncated EXFI tail") { growingFieldStateApplyTail(scene, trunc) }
    requireHybridEquals(listOf(4f, 4f, 4f, 4f), fieldInsetsOf(scene, 11)?.toList(), "truncated EXFI preserves previous state")

    // Clearing scene drops all cached insets.
    growingFieldStateClear(scene)
    requireHybridEquals(null, fieldInsetsOf(scene, 11), "clear drops cached FieldInsets")
}
