package exact.local.card

import exact.android.ExactModule
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import exact.android.ExactNativeFactory
import exact.android.ExactNativeInstance
import exact.android.ExactSlotted
import exact.local.card.sdk.CardFace

private class Card(module: ExactModule, props: Map<String, String>, events: ExactNativeEvents) :
    ExactNativeInstance(events) {
    override val view = CardFace(module.androidContext) { events.event("add") }

    init {
        setProps(props)
    }

    override fun setProps(props: Map<String, String>) {
        view.title = props["title"].orEmpty()
    }

    override fun slotChange(assigned: List<ExactSlotted>) {
        view.children = assigned.map { child -> CardFace.Child(child.id) { child.view } }
    }
}

private class CardModule(context: ExactModuleContext) : ExactModule(context) {
    override val views = mapOf(
        "compose-card" to ExactNativeFactory { module, props, events -> Card(module, props, events) },
    )
}

fun exactModule(context: ExactModuleContext): ExactModule = CardModule(context)
