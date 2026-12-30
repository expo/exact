package exact.local.card.sdk

import android.view.View
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.findViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.savedstate.SavedStateRegistryController
import androidx.savedstate.SavedStateRegistryOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner

/** Compose needs these owners in its window. The activity of an Exact app does not supply them. */
internal class WindowOwner private constructor() : SavedStateRegistryOwner {
    override val lifecycle = LifecycleRegistry(this)
    private val saved = SavedStateRegistryController.create(this)
    override val savedStateRegistry get() = saved.savedStateRegistry

    init {
        saved.performRestore(null)
        lifecycle.currentState = Lifecycle.State.RESUMED
    }

    companion object {
        fun install(root: View) {
            if (root.findViewTreeLifecycleOwner() != null) return
            val owner = WindowOwner()
            root.setViewTreeLifecycleOwner(owner)
            root.setViewTreeSavedStateRegistryOwner(owner)
        }
    }
}
