//! Bodies that hold a drawing or a view of a package, and calls that need their place.

use super::bare_actions::{shares_alike, uses};
use super::{accepted, compare, Outcome};
use contract_lower::{ComponentTier, DeclaredView, LowerOptions};

/// Four calls of `Card`, whose arguments follow a state, and one press in each.
fn cards(body: &str) -> String {
    let calls = "      Card(on=on, size=size)\n      Card(on=!on, size=12)\n".repeat(2);
    format!(
        r#"component App:
  state on = true
  state size = 10
  action flip:
    on = !on
    size = size + 1
  view:
    column:
      button "Flip" press=flip
{calls}component Card(on: bool, size: number):
  state n = 0
  action tap:
    n = n + 1
  view:
    row:
      button press=tap appearance="none":
        text `${{n}}`
{body}"#
    )
}

/// The calls stay out of a shared body, and the page is the one with every call expanded.
fn stays_inline(name: &str, src: &str) {
    let (shared, inline) = accepted(src);
    assert_eq!(uses(&shared), [], "{name}");
    assert_eq!(shared.encode(), inline.encode(), "{name}");
}

#[test]
fn a_body_shares_the_fixed_drawings_in_it() {
    let svg = r#"      svg width=size height=size viewBox="0 0 10 10" color="red" aria-hidden=true:
        g:
          path d="M0 0L10 10" stroke="currentColor"
"#;
    let arm = format!("      if on:\n{}", svg.replace("      ", "        "));
    for (name, body) in [("in a row", svg), ("in an arm", &arm)] {
        shares_alike(name, &cards(body), &[("Card", 4)]);
    }
}

#[test]
fn a_drawing_that_reads_the_body_stays_with_its_call() {
    let svg = |inner: &str| {
        format!("      svg width=10 height=10 viewBox=\"0 0 10 10\":\n        {inner}\n")
    };
    for (name, body) in [
        ("a prop in a shape", svg("circle cx=5 cy=5 r=size")),
        ("a state in a shape", svg("circle cx=5 cy=5 r=n")),
        (
            "a condition",
            svg("if on:\n          path d=\"M0 0L10 10\""),
        ),
        (
            "a prop on the drawing",
            svg("path d=\"M0 0L10 10\"").replace("height=10", "height=10 stroke-width=size"),
        ),
    ] {
        stays_inline(name, &cards(&body));
    }
}

/// Lowering reads what stands around these calls, or directly in the element around them.
#[test]
fn a_call_stays_inline_where_its_place_reads_it() {
    let label = r#"component App:
  state text = ""
  view:
    column:
      Field(name="First")
      Field(name="Last")
      label:
        text "City"
        Field(name="City")
      label:
        text "Street"
        Field(name="Street")
component Field(name: string):
  state value = ""
  action type(s: string):
    value = s
  view:
    row:
      input value=value input=type aria-label=name
"#;
    let swipe = r#"component App:
  view:
    column:
      scroll swipeTrailing=SwipeActions(ids=["pin"]) swipeContent="a":
        Mail(name="a")
        Pin()
      scroll swipeTrailing=SwipeActions(ids=["pin"]) swipeContent="a":
        Mail(name="a")
        Pin()
component Mail(name: string):
  view:
    column id="a" width="100%":
      text name
component Pin:
  state on = false
  action pin:
    on = !on
  view:
    button "Pin" id="pin" press=pin
"#;
    let popover = r#"component App:
  state on = true
  action flip:
    on = !on
  view:
    column:
      button "Flip" press=flip
      view id="menu" popover="auto":
        Outer(on=on)
        Outer(on=!on)
component Outer(on: bool):
  view:
    Inner(on=on)
component Inner(on: bool):
  state n = 0
  action tap:
    n = n + 1
  view:
    button press=tap appearance="none":
      text on ? `on ${n}` : `off ${n}`
"#;
    for (name, src) in [("label", label), ("swipe", swipe), ("popover", popover)] {
        let (shared, inline) = accepted(src);
        let plans = (Outcome::Accepted(shared), Outcome::Accepted(inline));
        compare(name, plans, &[]).unwrap();
    }
}

/// Both plans of a page that places the view `glass-card` of a package.
fn with_view(src: &str) -> (Outcome, Outcome) {
    let props = [
        ("title", "string"),
        ("tone", "option<enum<soft|loud>>"),
        ("tags", "string[]"),
    ];
    let view = DeclaredView {
        slot: true,
        extension: "local/card".into(),
        props: props.map(|(name, ty)| (name.into(), ty.into())).into(),
        events: std::sync::Arc::new(
            [("picked", "string"), ("change", "number")]
                .map(|(name, ty)| (name.into(), vec![ty.into()]))
                .into(),
        ),
        ..Default::default()
    };
    let mut file = contract_syntax::parse(src).unwrap();
    file.view_events
        .insert("glass-card".into(), view.events.clone());
    let checked = contract_types::check(&file, contract_lower::is_module_tag).unwrap();
    let analysis = contract_analyze::check(&checked).unwrap();
    let lower = |tier| {
        let mut options = LowerOptions::default();
        options
            .declared_views
            .insert("glass-card".into(), view.clone());
        let profile = contract_lower::Profile::Web;
        let lowered = contract_lower::lower_all_with_options(
            &checked, &analysis, None, false, profile, None, tier, options, None,
        );
        match lowered {
            Ok((plan, _)) => Outcome::Accepted(plan),
            Err(errors) => Outcome::Refused(errors[0].id.into()),
        }
    };
    (lower(ComponentTier::Frames), lower(ComponentTier::Inline))
}

#[test]
fn a_body_shares_a_view_whose_props_fit_in_it() {
    let page = |ty: &str, attrs: &str| {
        format!(
            r#"component App:
  state log = "none"
  action keep(id: string):
    log = id
  action flip:
    log = `${{log}}!`
  view:
    column:
      button log press=flip
      Card(value="soft", title=log, pick=keep):
        text log
      Card(value="loud", title="b", pick=keep):
        text "second"
component Card(value: {ty}, title: string, pick: action(string)):
  slot
  state n = 0
  action tap:
    n = n + 1
  view:
    glass-card {attrs} picked=pick:
      button press=tap appearance="none":
        text `${{title}} ${{n}}`
      children
"#
        )
    };
    let case = "enum<\"soft\", \"loud\">";
    for (name, ty, attrs, shared) in [
        ("a string", "string", "title=title", 2),
        ("a state", "string", "title=`${title} ${n}`", 2),
        ("a case", case, "title=title tone=value", 2),
        ("a string for a case", "string", "title=title tone=value", 0),
        ("a list", "string", "title=title tags=[value]", 0),
        ("a fixed list", "string", "title=title tags=[\"a\"]", 2),
        ("a fixed id", "string", "title=title id=\"card\"", 2),
        ("an id from the call", "string", "id=title", 0),
    ] {
        let outcomes = with_view(&page(ty, attrs));
        let Outcome::Accepted(plan) = &outcomes.0 else {
            panic!("{name}: {outcomes:?}");
        };
        let expected = if shared == 0 {
            vec![]
        } else {
            vec![("Card", shared)]
        };
        assert_eq!(uses(plan), expected, "{name}");
        compare(name, outcomes, &[]).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// `change=` carries a string on an `input`, but this view declares a number for it.
#[test]
fn a_declared_event_with_the_name_of_a_host_event_keeps_its_own_payload() {
    let src = r#"component App:
  state total = 0
  action add(n: number):
    total = total + n
  view:
    column:
      text `${total}`
      Card(pick=add)
      Card(pick=add)
component Card(pick: action):
  state n = 0
  action tap:
    n = n + 1
  view:
    glass-card change=pick:
      button press=tap appearance="none":
        text `${n}`
"#;
    for (name, src) in [
        ("bare", src.to_owned()),
        ("typed", src.replace("pick: action", "pick: action(number)")),
    ] {
        let outcomes = with_view(&src);
        assert!(matches!(outcomes.0, Outcome::Accepted(_)), "{name}");
        compare(name, outcomes, &[]).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn web_target_frames_non_alertdialog_popovers_and_computed_svgs() {
    let lower_for = |src: &str, web_target: bool| {
        let file = contract_syntax::parse(src).unwrap();
        let checked = contract_types::check(&file, contract_lower::tags::style).unwrap();
        let analysis = contract_analyze::check(&checked).unwrap();
        let run = |tier| {
            let mut options = LowerOptions::default();
            options.web_target = web_target;
            let (plan, _) = contract_lower::lower_all_with_options(
                &checked,
                &analysis,
                None,
                false,
                contract_lower::Profile::Web,
                None,
                tier,
                options,
                None,
            )
            .unwrap();
            plan
        };
        (run(ComponentTier::Frames), run(ComponentTier::Inline))
    };

    let popover = r#"component App:
  view:
    column:
      Tip(label="First")
      Tip(label="Second")
component Tip(label: string):
  state n = 0
  action tap:
    n = n + 1
  view:
    column:
      button press=tap appearance="none":
        text `${label} ${n}`
      view popover="auto":
        text label
"#;
    let (web_shared, web_inline) = lower_for(popover, true);
    assert_eq!(uses(&web_shared), [("Tip", 2)]);
    compare(
        "web popover",
        (Outcome::Accepted(web_shared), Outcome::Accepted(web_inline)),
        &[],
    )
    .unwrap();
    let (native_shared, _) = lower_for(popover, false);
    assert_eq!(uses(&native_shared), []);

    let alert = popover.replace(
        r#"popover="auto""#,
        r#"popover="manual" role="alertdialog""#,
    );
    let (alert_shared, _) = lower_for(&alert, true);
    assert_eq!(uses(&alert_shared), []);

    let svg = cards(
        r#"      svg width=10 height=10 viewBox="0 0 10 10":
        circle cx=5 cy=5 r=size
"#,
    );
    let (svg_shared, svg_inline) = lower_for(&svg, true);
    assert_eq!(uses(&svg_shared), [("Card", 4)]);
    compare(
        "web computed svg",
        (Outcome::Accepted(svg_shared), Outcome::Accepted(svg_inline)),
        &[],
    )
    .unwrap();
}
