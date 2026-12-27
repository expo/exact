@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.StaticLayout
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.EditText
import java.nio.ByteBuffer

internal const val INLINE_ATOMS = false
internal const val ATOM_PRESS = 0

typealias AtomNode = ContextNode
internal typealias AtomHit = ToggleHit
internal typealias Atom = IntRange
internal typealias PillEditText = EditText

internal inline val SceneNode.atoms: Any? get() = null
internal inline val SceneNode.hearsAtoms get() = false
internal inline val CanvasHitResult.atom: Atom? get() = null
internal inline fun SceneState.readAtoms(buf: ByteBuffer) {}
internal inline fun SceneState.removeAtoms(node: SceneNode) {}
internal inline fun SceneNode.atomPicture(url: String, density: Float) = 0
internal inline fun SceneNode.atomAround(offset: Int): IntRange? = null
internal inline fun SceneNode.atomSource(start: Int, end: Int) = ""
internal inline fun ExactCanvasView.layAtoms(node: SceneNode, width: Float) {}
internal inline fun ExactCanvasView.pressAtom(id: Int, atom: Atom, metaState: Int) {}
internal inline fun CanvasHitResult.pressAtom(node: SceneNode, sx: Float, sy: Float, x: Float, y: Float) = false
internal inline fun SceneNode.describeAtoms(info: AccessibilityNodeInfo) {}
internal inline fun SceneNode.atomPaint(measurer: TextMeasurer, ink: Int): LabelPaint? = null
internal inline fun CanvasPrimitives.textLeading(node: SceneNode, layout: StaticLayout) =
    if (FONT_LINES && lineOf(node.lineHeight) == 0f && layout.text is Spanned) 0f else leading(node, layout.paint as LabelPaint)
internal inline fun SceneNode.atomNamed(action: Int): Atom? = null
internal inline fun SpannableStringBuilder.appendMeasured(piece: String, style: LabelPaint, limit: Int, density: Float) {}
internal inline fun ExactFieldHost.syncPills(binding: ExactFieldHost.FieldBinding) {}
internal inline fun ExactFieldHost.redrawPills(urls: List<String>) {}
