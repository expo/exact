package exact.android

internal const val LIBRARY_SOCKETS = true

internal fun createLibrarySocketsFactory() = LibrarySocketsFactory()

internal fun installLibrarySockets(handle: Long) {
    LibrarySocketsNative.install(handle, createLibrarySocketsFactory())
}
