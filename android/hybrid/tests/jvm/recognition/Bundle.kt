package android.os

class Bundle(private vararg val alternatives: String) {
    fun getStringArrayList(key: String): ArrayList<String> {
        check(key == "results_recognition")
        return ArrayList(alternatives.toList())
    }
}
