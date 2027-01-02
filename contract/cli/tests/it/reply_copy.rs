//! `lower-reply-copy`: a root state that holds only copies of an answer outlives the `reset` of
//! another window.

const SHOP: &str = r#"type Me = { name: string, member: bool }
source order(text: string, token: string) -> string:
  url "https://shop.example/orders"
  method "POST"
  body json
source load(token: string) -> Me:
  url "https://shop.example/me"
routes nav:
  home "/":
    when token != "" else redirect login
  login "/login"
component App:
  state token = "" persist
  state receipt = ""
  state note = ""
  resource me = load(token) as shape Me else empty()
  derive greeting = `Hello ${me.name}`
  mutation ordered as shape string parallel
    then landed
  action enter:
    token = "ann"
    nav = reset(nav, "/")
  action leave:
    token = ""
    receipt = ""
    nav = reset(nav, "/login")
  action buy:
    send ordered = order("tea", token) key=token
  action landed(reply: string, by: string):
    if by == token:
      receipt = reply
  action write(text: string):
    note = text
  view:
    column:
      button "Sign in" press=enter
      button "Buy" press=buy
      button "Sign out" press=leave
      input value=note input=write aria-label="Note"
      text (failed(ordered) ? "Not ordered. Try again." : receipt)
      text `${greeting} ${note}`
"#;

fn named(edits: &[(&str, &str)]) -> Vec<String> {
    let source = edits.iter().fold(SHOP.to_owned(), |app, (from, to)| {
        assert!(app.contains(from), "{from}");
        app.replacen(from, to, 1)
    });
    let (result, warnings) = contract::compile_warned(&source);
    result.unwrap_or_else(|e| panic!("{e}\n{source}"));
    (warnings.into_iter())
        .filter(|w| w.id == "lower-reply-copy")
        .map(|w| w.message)
        .collect()
}

fn says(state: &str, answer: &str) -> String {
    format!(
        "`{state}` copies the answer to `{answer}`. When another window or tab calls `reset`, this one drops `{answer}` and keeps `{state}`, so the next person sees it. Show `{answer}` itself, or declare `{state}` and `{answer}` in the screen that uses them. If `{state}` is the sign-in, add `persist`, so that each window takes the change"
    )
}

#[test]
fn a_root_state_that_only_copies_an_answer_is_named() {
    assert_eq!(named(&[]), [says("receipt", "ordered")]);
    // Through a local.
    let local = (
        "receipt = reply",
        "let line = `${reply}!`\n      receipt = line",
    );
    assert_eq!(named(&[local]), [says("receipt", "ordered")]);
    // The answer of a resource, through a derive.
    let loaded = [
        ("receipt = reply", "receipt = \"\""),
        ("note = text", "note = greeting"),
    ];
    assert_eq!(named(&loaded), [says("note", "me")]);
}

#[test]
fn a_state_that_does_not_outlive_the_person_is_quiet() {
    for edits in [
        &[("state receipt = \"\"", "state receipt = \"\" persist")][..],
        &[("state receipt = \"\"", "state receipt = \"\" restore")],
        // Nobody signs in.
        &[(":\n    when token != \"\" else redirect login", "")],
        &[
            ("nav = reset(nav, \"/\")", "nav = go(nav, \"/\")"),
            ("nav = reset(nav, \"/login\")", "nav = go(nav, \"/login\")"),
        ],
        // The person writes it too.
        &[("note = text", "receipt = text")],
        &[("value=note input=write", "bind=receipt")],
        // It says that an answer came, and nothing of it.
        &[("receipt = reply", "receipt = \"Ordered\"")],
        &[(
            "receipt = reply",
            "receipt = pending(ordered) ? \"\" : \"Ordered\"",
        )],
        &[
            ("state receipt = \"\"", "state receipt = false"),
            ("    receipt = \"\"\n", ""),
            ("receipt = reply", "receipt = reply == \"ok\""),
            (": receipt)", ": \"\")"),
        ],
        // A task clears it with the sign-in, which each window hears of.
        &[(
            "  action write",
            "  action forgetAll:\n    receipt = \"\"\n  task left key=token:\n    change(forgetAll)\n  action write",
        )],
    ] {
        assert_eq!(named(edits), [""; 0], "{edits:?}");
    }
}
