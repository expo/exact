package android.content.pm

import android.content.ComponentName
import android.os.Bundle

class ActivityInfo(val metaData: Bundle)

class PackageManager {
    companion object {
        const val GET_META_DATA = 128
    }

    fun getActivityInfo(name: ComponentName, flags: Int): ActivityInfo {
        check(name.className == "exact.modules.exact_share.ShareTarget" && flags == GET_META_DATA)
        return ActivityInfo(Bundle(mapOf("exact.share" to "/inbox?link=url;title=title;note=text")))
    }
}
