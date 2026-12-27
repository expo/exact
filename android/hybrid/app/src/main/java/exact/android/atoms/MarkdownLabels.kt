@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.text.SpannableStringBuilder
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.EditText

// A Markdown text in an app without inline atoms: styled runs, and no pills among them.

internal const val ATOM_PRESS = 0

internal typealias AtomHit = ToggleHit
internal typealias Atom = IntRange
internal typealias PillEditText = EditText

internal class AtomText(wire: String, dark: Boolean) {
    private val runs = textRuns(wire)

    /** The only style of a text, which needs no spans. */
    fun paint(node: SceneNode, measurer: TextMeasurer, ink: Int): LabelPaint? =
        runs.singleOrNull()?.paintAlone(node, measurer, ink)

    fun styled(text: String, paintOf: (TextRun) -> LabelPaint): CharSequence {
        val styled = SpannableStringBuilder()
        for (run in runs) {
            val start = styled.length
            styled.appendRun(text.substring(start, minOf(start + run.length, text.length)), run, paintOf(run))
        }
        return styled
    }
}

open class AtomNode : ContextNode() {
    internal var atoms: AtomText? = null
}

internal fun SceneState.setAtoms(node: SceneNode, wire: String, dark: Boolean) =
    setAtoms(node, AtomText(wire, dark))

internal fun SceneState.setAtoms(node: SceneNode, atoms: AtomText?) {
    node.atoms = atoms
    node.cachedLayout = null
    node.singleLineState = 0
    markEnclosingRowDirty(node.id)
}

internal fun SceneState.removeAtoms(node: SceneNode) {
    node.atoms = null
}

internal fun ExactCanvasView.layAtoms(node: SceneNode, width: Float) {
    val atoms = node.atoms ?: return
    layRuns(node, width) { ink, _ ->
        atoms.styled(node.layoutText(node.text)) { it.paint(node, primitives.measurer, ink) }
    }
}

internal fun SpannableStringBuilder.appendMeasured(piece: String, style: LabelPaint, limit: Int, density: Float) =
    appendPiece(piece, style)

internal fun SceneNode.atomSource(start: Int, end: Int): String = text.substring(start, end)

internal inline val SceneNode.hearsAtoms get() = false
internal inline val CanvasHitResult.atom: Atom? get() = null
internal inline fun SceneNode.atomPicture(url: String, density: Float) = 0
internal inline fun SceneNode.atomAround(offset: Int): IntRange? = null
internal inline fun ExactCanvasView.pressAtom(id: Int, atom: Atom, metaState: Int) {}
internal inline fun CanvasHitResult.pressAtom(node: SceneNode, sx: Float, sy: Float, x: Float, y: Float) = false
internal inline fun SceneNode.describeAtoms(info: AccessibilityNodeInfo) {}
internal inline fun SceneNode.atomNamed(action: Int): Atom? = null
internal inline fun ExactFieldHost.syncPills(binding: ExactFieldHost.FieldBinding) {}
internal inline fun ExactFieldHost.redrawPills(urls: List<String>) {}
