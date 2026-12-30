import ExactAppModules
import Foundation

// When core is linked, DeviceProvider.swift supplies the module and its network state.
final class ExactDeviceModule: ExactModule {
  var readers: [UUID: () -> Void] = [:]

  override func destroy() {
    for finish in readers.values { finish() }
    readers.removeAll()
  }
}
