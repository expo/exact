// `perf render` (LLP 1144 D10): what the session's window gives Core Animation that can cost the render server an
// offscreen pass, read once from the model layer tree at rest. It waits as a screenshot does, for the pictures on
// screen, motion and canvases, and then, as the scroll-feel recorder's `rest` read does (`FeelPendingWork`), for the
// paragraphs still rastering, whose layers change when their ink arrives. The counter is the traces family's
// (`RenderInventoryIOS.swift`), which a development build always links.
#if EXACT_AGENT && (os(iOS) || os(tvOS))
import UIKit

extension Agent {
    func render(_ req: [String: Any]) -> [String: Any] {
        guard let inventory = TraceLink.renderInventory else {
            return ["error": "perf render: this build has no render inventory, which the traces family (ExactTraces) counts; an embedder calls ExactTraces.install() before it makes a session"]
        }
        let followed = req["scroller"]
        guard followed == nil || followed is Int || followed as? String == "page" else {
            return ["malformed": true, "error": "perf render: scroller is a view id or \"page\""]
        }
        // A full-screen presentation can detach the viewport from the window it covers
        func window() -> UIWindow? { presenter.viewport.window ?? session.view?.window }
        guard window() != nil else { return ["error": "perf render: the app has no window yet"] }
        // Settled once a pass ends with nothing pending: a scroll can bring a picture in while motion settles, and a
        // picture or a raster that lands can move what the pass before had settled
        var loading = 0, moving = false
        let end = Date(timeIntervalSinceNow: 6)
        repeat {
            (loading, moving) = settlePicture(req, in: window())
            while presenter.textRasters.inFlight > 0, Date() < end { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01)) }
            loading = session.rasters?.loadingOnScreen ?? 0
        } while (loading > 0 || moving || presenter.textRasters.inFlight > 0) && Date() < end
        guard let window = window() else { return ["error": "perf render: the app's window went away while it settled"] }
        // The scroller is looked up after the wait, in which a batch can replace it
        var scroller: UIScrollView?
        if let id = followed as? Int {
            guard let node = presenter.views[UInt32(clamping: id)] else { return ["error": "perf render: no view \(id) is mounted"] }
            guard let scroll = node.scrollView else {
                return ["error": "perf render: view \(id) does not scroll; name the node whose overflow scrolls, or page for the document's own scroller"]
            }
            scroller = scroll
        } else if followed != nil {
            scroller = presenter.documentScroller
        }
        if let scroller, scroller.window !== window {
            return ["error": "perf render: the scroller \(FrameSampler.scrollerName(scroller)) is not in the app's window"]
        }
        let began = CACurrentMediaTime()
        var r = inventory(window, scroller)
        r["ms"] = ((CACurrentMediaTime() - began) * 100_000).rounded() / 100
        if let scroller {
            r["scroller"] = FrameSampler.scrollerName(scroller)
            r["offset"] = (scroller.scrollSample.0 * 100).rounded() / 100
        }
        if loading > 0 { r["loading"] = loading }
        if moving { r["moving"] = true }
        if presenter.textRasters.inFlight > 0 { r["rastering"] = presenter.textRasters.inFlight }
        return r
    }
}
#endif
