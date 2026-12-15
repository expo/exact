package dev.exact.canvas

import android.os.Handler
import java.util.concurrent.ConcurrentLinkedQueue

/**
 * Input for the exact thread ([Owner]): a touch, a finger, a hover, a key, and what the reader tells of a drag (its
 * moves, its scrollers' questions). It runs before anything else queued there, in the order it came, and before a
 * turn's frame. A turn that overruns its display frame (an animation painting the page every frame) has the next turn
 * queued ahead of anything posted meanwhile: Choreographer's message carries the vsync's time, which came first.
 * Input posted plainly waited out turn after turn: a carousel's swipe, under a spring 20 ms a frame, was answered
 * 49 ms after its down and moved 169 ms after it, the finger already lifted at 133 ms (a Realme RMX3393). With this
 * and input's frame left to the turn ([Owner.produce]) it moved 40-60 ms after its down, 13 moves a swipe, not 5.
 */
internal class OwnerInputs(private val handler: Handler) {
    private val queued = ConcurrentLinkedQueue<Runnable>()
    private val due = Runnable { run() }

    /** Input is running ([run]): its frame waits for the turn already asked for, if one is ([Owner.produce]). */
    var running = false
        private set

    /** Run the input queued, in order. */
    fun run() {
        if (running) return
        running = true
        try { while (true) (queued.poll() ?: return).run() } finally { running = false }
    }

    /** Queue [r]: at the front of the thread's queue, after the input before it. */
    fun post(r: Runnable) {
        queued.add(r)
        handler.postAtFrontOfQueue(due)
    }
}
