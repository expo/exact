package dev.exact.canvas

/** A reader's move of scroller [id] by ([dx], [dy]) px, knowing revision [rev] of it ([Owner.scrolled]). */
internal class Moved(val id: Int, val dx: Float, val dy: Float, val rev: Int)

/**
 * [moves] as the exact thread applies them in one step: each run of consecutive moves of one scroller at one
 * revision summed into one. Each move applied is a whole act (its settle, commit, refinement and layout), so a
 * thread that fell behind and replayed every queued sample fell further behind; the view keeps
 * each move within the scroller's travel before it is queued ([Scrolling]), so a run lands where its sum lands.
 * Moves of other scrollers, or at another revision, keep their order.
 */
internal fun mergedMoves(moves: List<Moved>): List<Moved> {
    if (moves.size < 2) return moves
    val out = ArrayList<Moved>(moves.size)
    for (m in moves) {
        val last = out.lastOrNull()
        if (last != null && last.id == m.id && last.rev == m.rev) {
            out[out.size - 1] = Moved(m.id, last.dx + m.dx, last.dy + m.dy, m.rev)
        } else {
            out.add(m)
        }
    }
    return out
}
