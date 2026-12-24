#[test]
fn probe() {
    for (name, src) in [
        ("1-fn-enum-prop", r###"fn first() -> enum<"open", "done"> = "open"
component App:
  view:
    column:
      Child()
component Child(initial: string = first()):
  state draft = initial
  action edit:
    draft = "custom"
  view:
    button draft press=edit
"###),
        ("1-fn-enum-inject", r###"fn first() -> enum<"open", "done"> = "open"
component App:
  view:
    column:
      Child()
component Child:
  inject:
    initial: string = first()
  state draft = initial
  action edit:
    draft = "custom"
  view:
    button draft press=edit
"###),
        ("1-fn-enum-root", r###"fn first() -> enum<"open", "done"> = "open"
component App:
  inject:
    initial: string = first()
  state draft = initial
  action edit:
    draft = "custom"
  view:
    button draft press=edit
"###),
        ("2-bounded-prop", r###"component App:
  view:
    column:
      Child()
component Child(initial: number[1] = []):
  state ids = initial
  action grow:
    ids = [1, 2]
  view:
    column:
      button "Grow" press=grow
      for n in ids key=n:
        text `${n}`
"###),
        ("2-bounded-inject", r###"component App:
  view:
    column:
      Child()
component Child:
  inject:
    initial: number[1] = []
  state ids = initial
  action grow:
    ids = [1, 2]
  view:
    column:
      button "Grow" press=grow
      for n in ids key=n:
        text `${n}`
"###),
        ("2-bounded-root", r###"component App:
  inject:
    initial: number[1] = []
  state ids = initial
  action grow:
    ids = [1, 2]
  view:
    column:
      button "Grow" press=grow
      for n in ids key=n:
        text `${n}`
"###),
        ("3-literal-prop", r###"component App:
  view:
    column:
      Child()
component Child(initial: string = "open"):
  state status: enum<"open", "done"> = "done"
  action set:
    status = initial
  view:
    button status press=set
"###),
        ("3-literal-inject", r###"component App:
  view:
    column:
      Child()
component Child:
  inject:
    initial: string = "open"
  state status: enum<"open", "done"> = "done"
  action set:
    status = initial
  view:
    button status press=set
"###),
        ("3-literal-root", r###"component App:
  inject:
    initial: string = "open"
  state status: enum<"open", "done"> = "done"
  action set:
    status = initial
  view:
    button status press=set
"###),
        ("4-nested-prop", r###"component App:
  view:
    column:
      Child()
component Child(groups: number[][] = [1, 2].map(n => [])):
  derive rows = groups
  view:
    column:
      text `${rows.length}`
"###),
        ("4-nested-inject", r###"component App:
  view:
    column:
      Child()
component Child:
  inject:
    groups: number[][] = [1, 2].map(n => [])
  derive rows = groups
  view:
    column:
      text `${rows.length}`
"###),
        ("4-nested-root", r###"component App:
  inject:
    groups: number[][] = [1, 2].map(n => [])
  derive rows = groups
  view:
    column:
      text `${rows.length}`
"###),
        ("6-compare-prop", r###"component App:
  view:
    column:
      Child()
component Child(filter: string = "all"):
  state status: enum<"open", "done"> = "open"
  action set:
    status = "done"
  view:
    column:
      button status press=set
      if filter == "all" || status == filter:
        text "Shown"
"###),
        ("6-compare-inject", r###"component App:
  view:
    column:
      Child()
component Child:
  inject:
    filter: string = "all"
  state status: enum<"open", "done"> = "open"
  action set:
    status = "done"
  view:
    column:
      button status press=set
      if filter == "all" || status == filter:
        text "Shown"
"###),
        ("6-compare-root", r###"component App:
  inject:
    filter: string = "all"
  state status: enum<"open", "done"> = "open"
  action set:
    status = "done"
  view:
    column:
      button status press=set
      if filter == "all" || status == filter:
        text "Shown"
"###),
        ("7-list-provided", r###"component App:
  state ready = false
  state fallback = "none"
  action flip:
    ready = !ready
    fallback = "x"
  provide:
    initial = ready ? [1] : []
  view:
    column:
      button fallback press=flip
      Child()
component Child:
  inject:
    initial: number[1]
  state ids = initial
  action grow:
    ids = [1, 2]
  view:
    button "Grow" press=grow
"###),
        ("8-none-provided", r###"component App:
  state ready = false
  state fallback = "none"
  action flip:
    ready = !ready
    fallback = "x"
  provide:
    label = none
  view:
    column:
      button fallback press=flip
      Child()
component Child:
  inject:
    label: string?
  view:
    text (label ?? "unset")
"###),
        ("9-none-prop", r###"component App:
  state fallback = "none"
  action flip:
    fallback = "x"
  view:
    column:
      button fallback press=flip
      Child(label=none)
component Child(label: string?):
  view:
    text (label ?? "unset")
"###),
        ("10-list-prop", r###"component App:
  state ready = false
  action flip:
    ready = !ready
  view:
    column:
      button "x" press=flip
      Child(initial=(ready ? [1] : []))
component Child(initial: number[1]):
  state ids = initial
  action grow:
    ids = [1, 2]
  view:
    button "Grow" press=grow
"###),
    ] {
        match contract::compile(src) {
            Ok(p) => println!("PROBE {name}: ok, {} derives, {} bytes", p.derives.len(), p.encode().len()),
            Err(e) => println!("PROBE {name}: {} {}", e.id, e.message),
        }
    }
}
