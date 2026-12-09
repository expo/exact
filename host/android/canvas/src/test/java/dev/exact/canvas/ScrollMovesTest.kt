package dev.exact.canvas

import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class ScrollMovesTest {
    private fun listed(moves: List<Moved>) = moves.map { listOf(it.id, it.dx, it.dy, it.rev) }

    @Test fun aRunOfOneScrollerAtOneRevisionLandsAsItsSum() {
        val moves = listOf(Moved(3, 1f, 10f, 7), Moved(3, -2f, 20f, 7), Moved(3, 0.5f, -4f, 7))
        assertEquals(listOf(listOf(3, -0.5f, 26f, 7)), listed(mergedMoves(moves)))
    }

    @Test fun anotherScrollerOrRevisionEndsTheRunAndOrderIsKept() {
        val moves = listOf(
            Moved(3, 0f, 10f, 7), Moved(3, 0f, 5f, 7),
            Moved(4, 0f, 1f, 7),
            Moved(3, 0f, 2f, 7),
            Moved(3, 0f, 3f, 8), Moved(3, 0f, 4f, 8),
        )
        assertEquals(
            listOf(listOf(3, 0f, 15f, 7), listOf(4, 0f, 1f, 7), listOf(3, 0f, 2f, 7), listOf(3, 0f, 7f, 8)),
            listed(mergedMoves(moves)),
        )
    }

    @Test fun noMoveOrOneMoveIsReturnedAsItIs() {
        val none = emptyList<Moved>()
        assertSame(none, mergedMoves(none))
        val one = listOf(Moved(3, 1f, 2f, 7))
        assertSame(one, mergedMoves(one))
    }
}
