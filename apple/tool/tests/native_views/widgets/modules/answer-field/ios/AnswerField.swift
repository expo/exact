import ExactAppModules
import SwiftUI
import UIKit

final class AnswerFieldModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [AnswerField.tag: AnswerField.factory { _, events in AnswerField(events: events) }]
  }
}

@MainActor private final class Model: ObservableObject {
  @Published var text = ""
  @Published var shape = AnswerShape.automatic
  @Published var placeholder = ""

  weak var owner: AnswerField?
}

private final class AnswerField: LocalAnswerField_AnswerField {
  private let model = Model()
  private lazy var content = UIHostingConfiguration {
    Editor(model: model)
  }.margins(.all, 0).makeContentView()
  override var view: UIView { content }

  override func update(_ props: Props) {
    model.owner = self
    if model.text != props.value { model.text = props.value }
    if model.shape != props.shape { model.shape = props.shape }
    if model.placeholder != props.placeholder { model.placeholder = props.placeholder }
  }

  override func destroy() {
    model.owner = nil
  }
}

private struct Editor: View {
  @ObservedObject var model: Model

  var body: some View {
    let field = TextField(
      model.placeholder,
      text: Binding {
        model.text
      } set: { value in
        guard model.text != value else { return }
        model.text = value
        try? model.owner?.emitChanged(value)
      })
    Group {
      if #available(iOS 27, *) {
        field.textFieldStyle(.bordered).textInputBorderShape(border)
      } else {
        field.textFieldStyle(.roundedBorder)
      }
    }
    .fixedSize(horizontal: false, vertical: true)
    .onGeometryChange(for: CGSize.self) {
      $0.size
    } action: {
      model.owner?.events.intrinsicSize($0)
    }
  }

  @available(iOS 27, *)
  private var border: TextInputBorderShape {
    switch model.shape {
    case .automatic: .automatic
    case .capsule: .capsule
    case .roundedRectangle: .roundedRectangle
    }
  }
}
