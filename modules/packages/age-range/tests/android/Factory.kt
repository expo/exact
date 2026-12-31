package com.google.android.play.agesignals

import android.app.Activity

object AgeSignalsManagerFactory {
    fun create(activity: Activity): AgeSignalsManager = activity.manager
}
