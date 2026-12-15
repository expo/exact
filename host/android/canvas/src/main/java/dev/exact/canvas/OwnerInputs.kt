package dev.exact.canvas

import android.os.Handler
import java.util.concurrent.ConcurrentLinkedQueue

/**
 * Input for the exact thread ([Owner]): a touch, a finger, a hover, a key, and what the reader tells of a drag (its
 * moves, its scrollers' questions). It runs before anything else queued there, in the order it came, and before a
 * turn's frame. A turn that overruns its display frame (an animation painting the page every frame) has the next turn
 * queued ahead of anything posted meanwhile: Choreographer's message carries the vsync's time, which came first.
 * Input posted plainly waited out turn after turn: a carousel's swipe, under a spring 20 ms a frame, was answered
 * 49 ms after its down and moved 169 ms after it, the finger already lifted at 133 ms (a Realme RMX3393). Input here
 * waits out no turn, and its frame is left to the turn already asked for ([Owner.produce]).
 *
 * What the reader sends that input must not overtake keeps its ordinary place in the thread's queue ([postOrdered]): a
 * window change, since a scroll is taken in the window the reader sent it in, and a boot, which empties the scrolls
 * owed to the reader before it. Input sent after one waits for it.
 *
 * A scroll step does not go ahead ([postStep]). A step takes the moves sent while it waits, and one that never waits
 * takes one move: each move of a fast swipe was then a step of its own, 13 ms each on that phone, run back to back ahead
 * of the turn, and what the turn animates stood still for up to 215 ms. A step keeps the place a plain post gives it,
 * and a turn that comes first takes it before its frame: one step a frame, each in the frame of the turn it waited for.
 */
internal class OwnerInputs(private val handler: Handler) {
    /** Work that keeps its ordinary place ([postOrdered]): [reached] once the thread's queue came to it. */
    private class Ordered(val work: Runnable) { @Volatile var reached = false }

    private val queued = ConcurrentLinkedQueue<Any>()
    private val due = Runnable { run() }
    private var draining = false

    /** Input is running ([run]): its frame waits for the turn already asked for, if one is ([Owner.produce]). */
    var running = false
        private set

    /** Run the input queued, in order, as far as work whose place the thread's queue has not come to. */
    fun run() {
        if (draining) return
        draining = true
        try {
            while (true) when (val next = queued.peek() ?: return) {
                is Ordered -> { if (!next.reached) return; queued.poll(); next.work.run() }
                else -> { queued.poll(); running = true; try { (next as Runnable).run() } finally { running = false } }
            }
        } finally { draining = false }
    }

    /** Queue [r]: at the front of the thread's queue, after the input before it. Whether it will run: not on a thread
     * that is ending and takes no more, unless a run asked for earlier already took it. */
    fun post(r: Runnable): Boolean {
        queued.add(r)
        return handler.postAtFrontOfQueue(due) || !queued.remove(r)
    }

    /** Queue the scroll step [r] where a plain post would run it, or before the next turn's frame if that comes first
     * ([run]), in order with the input around it either way. Whether it will run, as [post]. */
    fun postStep(r: Runnable): Boolean {
        queued.add(r)
        return handler.post(due) || !queued.remove(r)
    }

    /** Queue [r] where a plain post would run it, after the input before it and before the input after it. Whether
     * it will run, as [post]. */
    fun postOrdered(r: Runnable): Boolean {
        val ordered = Ordered(r)
        queued.add(ordered)
        return handler.post { ordered.reached = true; run() } || !queued.remove(ordered)
    }
}
