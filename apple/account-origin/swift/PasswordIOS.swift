@MainActor
func passwordSheet(
  _ window: UIWindow, _ service: String, _ finish: @escaping (String?, String?) -> Void
) -> AuthSheet {
  let alert = UIAlertController(
    title: "Sign in to \(service)", message: nil, preferredStyle: .alert)
  alert.addTextField {
    $0.placeholder = "User name"
    $0.textContentType = .username
    $0.autocapitalizationType = .none
    $0.autocorrectionType = .no
  }
  alert.addTextField {
    $0.placeholder = "Password"
    $0.isSecureTextEntry = true
    $0.textContentType = .password
  }
  let fields = alert.textFields!
  let clear = { fields.forEach { $0.text = nil } }
  alert.addAction(
    UIAlertAction(title: "Cancel", style: .cancel) { _ in
      clear()
      finish(nil, nil)
    })
  alert.addAction(
    UIAlertAction(title: "Sign in", style: .default) { _ in
      let user = fields[0].text
      let password = fields[1].text
      clear()
      finish(user, password)
    })
  return PasswordSheet(
    show: {
      guard let root = window.rootViewController, root.presentedViewController == nil else {
        return false
      }
      root.present(alert, animated: true)
      return true
    },
    dismiss: {
      clear()
      alert.dismiss(animated: false)
    })
}
