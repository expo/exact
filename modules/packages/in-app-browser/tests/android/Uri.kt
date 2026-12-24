package android.net

class Uri private constructor(private val text: String) {
    companion object {
        fun parse(text: String) = Uri(text)
    }
    val scheme = text.substringBefore(':').lowercase()
    private val authority = text.substringAfter("://", "").substringBefore('/').substringAfterLast('@')
    val host = authority.substringBefore(':')
    val port = authority.substringAfter(':', "").toIntOrNull() ?: -1
    fun normalizeScheme() = Uri(scheme + ":" + text.substringAfter(':'))
    override fun toString() = text
}
