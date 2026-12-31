package com.google.android.gms.common.util

object UidVerifier {
    fun isGooglePlayServicesUid(context: android.app.Service, uid: Int) = uid == 12345
}
