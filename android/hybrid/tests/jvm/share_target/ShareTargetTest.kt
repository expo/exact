package exact.modules.exact_share

import android.content.Intent
import android.widget.Toast

private const val PAGE = "https://example.org/a?b=1&c=2#d"
private const val PAGE_VALUE = "https%3A%2F%2Fexample.org%2Fa%3Fb%3D1%26c%3D2%23d"

private fun route(target: String, title: String, text: String, expected: String?) {
    val got = shareRoute(target, title, text)
    check(got == expected) { "$target, $title, $text: $got" }
}

private fun send(vararg extras: Pair<String, CharSequence>): ShareTarget {
    val target = ShareTarget()
    target.intent.extras += extras
    ShareTarget::class.java.getDeclaredMethod("onCreate", android.os.Bundle::class.java).apply { isAccessible = true }
        .invoke(target, null)
    check(target.finished == 1)
    return target
}

fun main() {
    val all = "/inbox?link=url;title=title;note=text"
    // A browser puts the page's address in the text and its title in the subject.
    route(all, "A page", " $PAGE\n", "/inbox?link=$PAGE_VALUE&title=A%20page")
    route(all, "", "Tea & cake + 1%", "/inbox?note=Tea%20%26%20cake%20%2B%201%25")
    route(all, "", "Read $PAGE", "/inbox?note=Read%20$PAGE_VALUE")
    route(all, "", "é🚀", "/inbox?note=%C3%A9%F0%9F%9A%80")
    route("/inbox?note=text", "A page", PAGE, "/inbox?note=$PAGE_VALUE")
    // An app that takes no text gets the one link in it.
    route("/inbox?link=url", "", "Read $PAGE", "/inbox?link=$PAGE_VALUE")
    route("/inbox?link=url", "", "$PAGE or https://example.com", null)
    for (text in listOf("https://me:secret@example.org/", "ftp://example.org/a", "https://", "a note", ""))
        route("/inbox?link=url", "A page", text, null)
    route(all, "A page", "", null)
    route("/inbox?title=title", "A page", PAGE, "/inbox?title=A%20page")
    // The title keeps whole characters, and a share holds 64 KiB.
    route("/inbox?title=title", "a".repeat(4_095) + "🚀", "", "/inbox?title=" + "a".repeat(4_095))
    route(all, "", "a".repeat(65_536), "/inbox?note=" + "a".repeat(65_536))
    route(all, "", "é".repeat(32_769), null)

    val (launch, share) = send(Intent.EXTRA_SUBJECT to "A page", Intent.EXTRA_TITLE to "Preview", Intent.EXTRA_TEXT to PAGE).started
    check(launch.action == Intent.ACTION_MAIN && launch.categories == listOf(Intent.CATEGORY_LAUNCHER) && launch.data == null)
    check(share.action == Intent.ACTION_VIEW)
    check(share.data?.text == "https://localhost/inbox?link=$PAGE_VALUE&title=A%20page")
    for (intent in listOf(launch, share)) {
        check(intent.target == "exact.android.ExactActivity")
        check(intent.flags == 0x34000000) { "The share would open a second window" }
    }
    check(send(Intent.EXTRA_TITLE to "Preview", Intent.EXTRA_TEXT to PAGE).started[1].data!!.text.endsWith("&title=Preview"))
    check(Toast.shown == 0)
    check(send().started.isEmpty() && Toast.shown == 1)
}
