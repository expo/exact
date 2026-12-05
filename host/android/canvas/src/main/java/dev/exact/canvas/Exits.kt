package dev.exact.canvas

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * The exit reasons Android kept for the app's earlier processes ([ApplicationExitInfo], API 30), told to the launch
 * parts once the library is loaded: Observe reports a native crash outside Rust from them
 * (`modules/observe/android/exits.rs`).
 */
internal object Exits {
    /** As many as a process remembers of its predecessors (`exits.rs`, `PROCESSES`). */
    private const val MAX = 16

    fun report(app: Context) {
        if (android.os.Build.VERSION.SDK_INT < 30) return
        try {
            val manager = app.getSystemService(ActivityManager::class.java) ?: return
            Native.exits(json(manager.getHistoricalProcessExitReasons(null, 0, MAX)))
        } catch (e: Exception) {
            android.util.Log.w("exact", "exit reasons: not read", e)
        }
    }

    fun json(exits: List<ApplicationExitInfo>): String = JSONObject().put("exits", JSONArray(exits.map {
        JSONObject().put("pid", it.pid).put("timestamp", it.timestamp).put("reason", it.reason)
            .put("status", it.status).put("description", it.description ?: "")
    })).toString()
}
