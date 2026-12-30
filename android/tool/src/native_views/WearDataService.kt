package dev.exact.wear

import android.content.Intent
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import com.google.android.gms.common.util.UidVerifier
import com.google.android.gms.wearable.WearableListenerService

/** Handle watch updates in onDataChanged. Any installed app can start or bind the service. */
abstract class WearDataService : WearableListenerService() {
    final override fun onCreate() = super.onCreate()

    final override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        stopSelf(startId)
        return START_NOT_STICKY
    }

    final override fun onUnbind(intent: Intent) = super.onUnbind(intent)

    final override fun onBind(intent: Intent): IBinder {
        val listener by lazy { super.onBind(intent) }
        // Android shares this Binder between callers. Check each transaction, even after a
        // successful delivery on the same binding.
        return object : Binder() {
            override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
                if (UidVerifier.isGooglePlayServicesUid(this@WearDataService, getCallingUid())) {
                    return listener?.transact(code, data, reply, flags) ?: false
                }
                if (flags and FLAG_ONEWAY == 0) {
                    reply?.writeException(SecurityException("Only Google Play services can deliver watch events."))
                }
                return true
            }
        }
    }
}
