package exact.local.card.sdk

import android.content.Context
import android.view.View
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.AbstractComposeView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

/** A Compose card around the children that the page gives it. */
class CardFace(context: Context, private val add: () -> Unit) : AbstractComposeView(context) {
    class Child(val id: Long, val view: () -> View)

    var title by mutableStateOf("")
    var children by mutableStateOf(emptyList<Child>())

    override fun onAttachedToWindow() {
        WindowOwner.install(rootView)
        super.onAttachedToWindow()
    }

    @Composable
    override fun Content() {
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(title)
                for (child in children) key(child.id) {
                    AndroidView(factory = { child.view() }, modifier = Modifier.fillMaxWidth())
                }
                Button(onClick = add) { Text("Compose: add one") }
            }
        }
    }
}
