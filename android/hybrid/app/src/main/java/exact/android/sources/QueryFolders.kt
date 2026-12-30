package exact.android

import android.content.Context

internal fun queryFolders(context: Context, waker: AuthFenceWaker): AuthFenceWaker =
    QueryFolders(context.applicationContext, waker)

internal class QueryFolders(private val app: Context, owner: AuthFenceWaker) : AuthFenceWaker by owner {
    fun folder(index: Int): String = (if (index == 0) app.filesDir else app.cacheDir).absolutePath
}
