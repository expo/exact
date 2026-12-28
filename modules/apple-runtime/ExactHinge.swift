import ExactModules
import UIKit

extension ExactModuleContext {
  @_spi(Sensors) public func hingeView(_ call: CallContext) throws -> UIView? {
    try sdk(call).anchor
  }
}
