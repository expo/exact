import UIKit

let nextFieldTitle: String? = nil
enum FieldPost { case input, change, submit }

@MainActor
func postFieldCompletion(
  _ session: UnsafeMutableRawPointer, _ target: UnsafePointer<ExactSceneTarget>, _: OpaquePointer,
  _: UInt32, _: UInt32, _ offset: UInt32, _ bytes: UnsafePointer<UInt8>?, _ count: Int, _: Bool,
  _ queued: inout Bool, _: inout Int
) -> Bool {
  let host = Unmanaged<SessionView>.fromOpaque(session).takeUnretainedValue()
  let start = Int(offset)
  let value = UnsafeBufferPointer(start: bytes!.advanced(by: start), count: count - start)
  host.pending = (target.pointee, String(decoding: value, as: UTF8.self), .change)
  queued = true
  return true
}

func readFieldCompletion(
  _: UnsafeMutableRawPointer, _: UInt32, _: inout Int, _ reported: Bool?
) -> Bool? { reported }

@MainActor
func postFieldSubmit(
  _ session: UnsafeMutableRawPointer, _ target: UnsafePointer<ExactSceneTarget>, _: OpaquePointer,
  _ queued: inout Bool
) -> Bool {
  let host = Unmanaged<SessionView>.fromOpaque(session).takeUnretainedValue()
  host.pending = (target.pointee, "", .submit)
  queued = true
  return true
}

extension TextAreaProbeMain {
  static func checkKanaSelection(
    _ host: SessionView, _ id: UInt32, _ field: TextInputView, selectSuffix: () -> Void
  ) {
    let s = host.snapshot!
    if field is UITextView {
      check(field.resignFirstResponder(), "textarea kept focus before assignment")
    }
    s.texts[id] = "か\u{3099}X"
    host.fieldFace(id)
    check(
      field.markedTextRange == nil
        && field.textInputText.utf16.elementsEqual([0x304B, 0x3099, 0x58]),
      "missing decomposed kana in editor \(id)")
    s.texts[id] = "がX"
    host.fieldFace(id)
    selectSuffix()
    check(
      field.isFirstResponder && field.textInputText.utf16.elementsEqual([0x304C, 0x58])
        && field.selectedTextRange.flatMap { field.text(in: $0) } == "X",
      "normalizing kana must select X at 1..<2 in editor \(id)")
  }

  static func checkNormalizationEvents() {
    let composed = "がX"
    let decomposed = "か\u{3099}X"
    enum Finish { case blur, enter, burst, unchanged, nextEdit }
    for single in [true, false] {
      for finish in [Finish.enter, .blur, .burst, .unchanged, .nextEdit] {
        if !single && finish == .enter { continue }
        let host = SessionView()
        let scene = host.snapshot!
        let field: TextInputView = single ? UITextField() : SceneTextArea(frame: .zero)
        let name = single ? "field" : "textarea"
        field.tag = 1
        host.views[1] = field
        let flags = SceneFlag.editable | SceneFlag.fieldInput | SceneFlag.fieldChange
        scene.nodes[1] = ExactSceneNode(
          node: 1, generation: 1,
          flags: flags | (single ? SceneFlag.fieldSubmit : SceneFlag.fieldMultiline))
        if finish == .unchanged { scene.texts[1] = composed }
        host.fieldFace(1)
        host.textInputDidBegin(field)
        func publish(_ text: String, queued: Bool = false) {
          scene.header.revision += 1
          scene.texts[1] = text
          host.fieldFace(1)
          host.settleFields(queued ? [1] : [])
        }
        if finish == .nextEdit {
          field.textInputText = composed
          host.textInputDidEdit(field)
          field.textInputText = decomposed
          let caret = NSRange(location: 3, length: 0)
          field.selectedTextRange = field.textInputRange(caret)
          publish(composed)
          host.textInputDidEdit(field)
          check(
            host.posts.map(\.2) == [.input, .input]
              && host.posts.map { Array($0.1.utf16) } == [
                Array(composed.utf16), Array(decomposed.utf16),
              ]
              && field.textInputSelection == caret,
            "\(name) lost the newer spelling or its caret")
          continue
        }
        let inputs = finish == .burst ? ["か", "か\u{3099}", decomposed] : [decomposed]
        for text in inputs {
          field.textInputText = text
          host.textInputDidEdit(field)
        }
        if finish == .unchanged { publish(composed) }
        let submit = single && (finish == .enter || finish == .burst)
        if submit {
          check(!host.textFieldShouldReturn(field as! UITextField), "Return was not consumed")
        } else {
          host.textInputDidEnd(field)
        }
        if finish == .burst {
          publish("か", queued: true)
          publish("が", queued: true)
        }
        if finish != .unchanged { publish(composed) }
        host.fieldCompletionInputsDrained(0)
        host.fieldCompletionDidRun(host.session!, reported: true)
        host.fieldCompletionInputsDrained(0)
        let events =
          Array(repeating: FieldPost.input, count: inputs.count)
          + [.change] + (submit ? [.submit] : [])
        let expected = finish == .unchanged ? decomposed : composed
        let payloads = inputs + [decomposed] + (submit ? [""] : [])
        check(
          host.posts.map(\.2) == events
            && host.posts.map { Array($0.1.utf16) } == payloads.map { Array($0.utf16) }
            && field.textInputText.utf16.elementsEqual(expected.utf16),
          "\(name) lost events on \(finish) during normalization")
      }
    }
  }
}
