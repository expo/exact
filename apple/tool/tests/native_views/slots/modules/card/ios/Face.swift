import ExactAppModules
import SwiftUI
import UIKit

final class Card: UIView {
  var title = "" { didSet { render() } }
  var children: [ExactSlotted] = [] { didSet { render() } }

  private func render() {
    let config = UIHostingConfiguration { [title, children] in
      VStack(spacing: 8) {
        Text(title)
        ForEach(title == "Waiting" ? [] : children) { child in ExactSlottedView(child) }
      }.padding(.horizontal, 20)
    }.margins(.all, 0)
    if let current = subviews.first as? UIContentView {
      current.configuration = config
    } else {
      let content = config.makeContentView()
      content.frame = bounds
      content.autoresizingMask = [.flexibleWidth, .flexibleHeight]
      addSubview(content)
    }
  }
}
