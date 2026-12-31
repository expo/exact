use super::{acquire_simulator, run_simulator_sources};

#[test]
fn pan_reports_incremental_window_points_and_one_release() {
    let src = include_str!("../../../transform/TransformHost.swift");
    let start = src.find("class ScrollPolicyPan:").unwrap();
    let end = src.find("private final class PresentationPolicy").unwrap();
    let gate = src[start..end].trim_end().trim_end_matches("@MainActor");
    // Let the probe supply location and velocity and observe failure before UIKit resets.
    let layout = include_str!("../../../transform/LayoutPan.swift")
        .replace("final class LayoutPan:", "class LayoutPan:");
    let directions = include_str!("../../../transform/PanDirections.swift");
    let axis = include_str!("../../../transform/AxisLayoutPan.swift");
    let selection = include_str!("../../../transform/PanSelection.swift");
    let ink = include_str!("../../../../apps/apple-gestures/ink/modules/ink/ios/InkSurface.swift");
    let modules = include_str!("../../../../modules/apple-runtime/ExactAppModules.swift");
    let providers = include_str!("../../../native-views/NativeProviders.swift");
    let mount = include_str!("../../../native-views/NativeMount.swift");
    let native = include_str!("../../../native-views/NativeViewHost.swift");
    let (container, _) = native.split_once("extension SessionView {").unwrap();
    let slots = &native[native
        .find("@inline(__always) private func assignNativeSlots")
        .unwrap()..];
    let owner = include_str!("../../../transform/TouchOwner.swift");
    let scroll = include_str!("../../../swift/GestureScroll.swift");
    let view = include_str!("../../../surface/swift/SurfaceView.swift");
    let leaves = view[view.find("  func leaves(").unwrap()..]
        .split_inclusive("\n  }\n")
        .next()
        .unwrap();
    let input = include_str!("../../../surface/swift/TouchInput.swift");
    let surface = input[input.find("private final class SurfacePan:").unwrap()
        ..input.find("extension UIGestureRecognizer").unwrap()]
        .replace("final class SurfacePan:", "class SurfacePan:");
    let probe = include_str!("Pan.swift").replace("// SurfaceView.leaves", leaves);
    let source = format!("{directions}\n{scroll}\n{modules}\n{providers}\n{mount}\n{container}\n{slots}\n{ink}\n@MainActor {gate}\n{layout}\n{axis}\n{selection}\n{surface}\n{probe}");
    let sim = acquire_simulator();
    run_simulator_sources(
        sim.as_ref(),
        &[&source, owner],
        "incremental pan passed",
        true,
    );
    run_simulator_sources(sim.as_ref(), &[&source], "wrong ink decision", false);
}
