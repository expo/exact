package android.app

import android.content.Context
import android.content.Intent
import android.os.Bundle

open class Activity : Context() {
    companion object { const val RESULT_OK = -1 }
    val isDestroyed = false
    val isFinishing = false
    var isTaskRoot = true
    var behind = false
    val onBackInvokedDispatcher = android.window.OnBackInvokedDispatcher()
    open fun onBackPressed() = finish()
    fun moveTaskToBack(nonRoot: Boolean): Boolean {
        behind = nonRoot || isTaskRoot
        return behind
    }
    var intent = Intent()
    val started = mutableListOf<Intent>()
    var finished = false
    open fun onDestroy() = Unit
    open fun onCreate(state: Bundle?) = Unit
    fun startActivity(intent: Intent) { started.add(intent) }
    fun finish() { finished = true }
    fun requestPermissions(names: Array<String>, code: Int): Unit = error("An icon needs no permission")
    fun startActivityForResult(intent: Intent, code: Int): Unit = error("An icon opens no other app")
    fun finishActivity(code: Int) = Unit
}
