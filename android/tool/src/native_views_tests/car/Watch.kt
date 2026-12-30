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
    Binder.caller = 10002
    check(binding.transact(1, Parcel(), null, Binder.FLAG_ONEWAY))
    check(watch.deliveries == 0)
    check(watch.binds == 0)
    for (uid in listOf(10001, 12345, 10002, 12345)) {
        Binder.caller = uid
        val reply = Parcel()
        binding.transact(1, Parcel(), reply, 0)
        check((reply.refusal is SecurityException) == (uid != 12345))
    }
    check(watch.deliveries == 2 && watch.binds == 1)
}
