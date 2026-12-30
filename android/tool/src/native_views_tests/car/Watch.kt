package com.example.charge

import android.content.Intent
import android.os.Binder
import android.os.Parcel
import dev.exact.wear.WearDataService

class Watch : WearDataService()

fun main() {
    val watch = Watch()
    watch.onStartCommand(Intent(), 0, 7)
    check(watch.stopped == listOf(7))
    val binding = checkNotNull(watch.onBind(Intent()))
    for (uid in listOf(10001, 12345, 10002)) {
        Binder.caller = uid
        val reply = Parcel()
        binding.transact(1, Parcel(), reply, 0)
        check((reply.refusal is SecurityException) == (uid != 12345))
    }
    check(watch.deliveries == 1)
}
