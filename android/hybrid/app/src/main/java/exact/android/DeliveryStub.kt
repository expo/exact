@file:Suppress("NOTHING_TO_INLINE")

package exact.android

import android.content.Context
import android.content.res.AssetManager

/**
 * The files a launch runs from. Without `delivery.json` they are the APK's assets, and a build
 * with it compiles `delivery/ExactDelivery.kt` in place of this file.
 */
internal typealias ReleaseFiles = AssetManager

internal const val SIGNED_PICTURES = false

internal inline fun Context.pictureFiles(apk: AssetManager) = apk

internal inline fun AssetManager.pictureSource(name: String): android.graphics.ImageDecoder.Source? =
    android.graphics.ImageDecoder.createSource(this, name)

internal inline fun Context.releaseFiles(): ReleaseFiles = assets

internal inline fun ExactActivity.openRelease(open: (ByteArray, String?) -> Long): Long {
    if (COLLECTION) return openRecords { open(assets.open("app.plan").use { it.readBytes() }, null) }
    return open(assets.open("app.plan").use { it.readBytes() }, null)
}

internal inline fun ExactActivity.releaseShown() {}
