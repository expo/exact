package exact.android

internal object FrameDocumentTest {
    @JvmStatic
    fun main(args: Array<String>) {
        val page = FrameDocument("data:text/html,Credits", flags = 2)
        check(!page.scripts && page.listens && page.inline && page.canLoad)
        check(!page.copy(source = "file:///private/index.html").canLoad)
        val active = FrameDocument("https://example.com/", flags = 1)
        check(active.canLoad && active.scripts && !active.listens)
        check(FrameDocument.link("https") && FrameDocument.link("http"))
        check(!FrameDocument.link("javascript") && !FrameDocument.link("file"))
        check(!page.finish())
        page.start()
        check(page.finish() && !page.finish())
        page.start()
        var disposed = false
        check(page.rendererGone { disposed = true })
        page.start()
        check(disposed && page.gone && !page.finish())
    }
}
