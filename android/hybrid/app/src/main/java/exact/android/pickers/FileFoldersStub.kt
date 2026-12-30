package exact.android

import android.content.ContentResolver
import android.net.Uri

internal const val FOLDER = 0

internal fun ContentResolver.folderFiles(tree: Uri, accept: FileAccept): List<PickSource> =
    error("This app has no folder input")
