package android.provider

object OpenableColumns { const val SIZE = "size" }

object MediaStore {
    const val ACTION_PICK_IMAGES = "android.provider.action.PICK_IMAGES"
    const val EXTRA_PICK_IMAGES_MAX = "max"
    fun getPickImagesMaxLimit() = 100
}
