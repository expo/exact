//! `persist key="scheme"`: a saved value outlives a new place or name of its state.
use crate::stores_within::assert_store_line;
use contract_syntax::fmt::format_canonical;

const STORE: &str =
    include_str!("../../../../engine/core-plan/tests/fixtures/scheme-store.contract");

/// The names that hosts save the states of `source` under.
fn saved(source: &str) -> Vec<String> {
    let plan = contract::compile(source).unwrap_or_else(|e| panic!("{e}\n{source}"));
    let kept = plan.slots.iter().filter(|s| s.persist);
    kept.map(|s| plan.str(s.name).to_owned()).collect()
}

fn refused(source: &str) -> contract::CompileError {
    let error = contract::compile(source).map_or_else(|e| e, |_| panic!("accepted:\n{source}"));
    assert_eq!(error.id, "type-persist-key", "{error}");
    error
}

#[test]
fn a_key_names_the_saved_value_whatever_the_alias() {
    assert_eq!(saved(STORE), ["scheme"]);
    assert_eq!(saved(&STORE.replace("appearance", "look")), ["scheme"]);
    // Without a key the value is saved under the state's name, as before.
    let plain = STORE.replace(" key=\"scheme\"", "");
    assert_eq!(saved(&plain), ["appearance.scheme"]);
    assert_eq!(saved(&plain.replace("appearance", "look")), ["look.scheme"]);
    // Any state name is a key, also one with a hyphen.
    let hyphen = STORE.replace("key=\"scheme\"", "key=\"color-scheme\"");
    assert_eq!(saved(&hyphen), ["color-scheme"]);
    // An alias that an installed app has already used is a key too.
    let renamed = STORE.replace("appearance", "look");
    let renamed = renamed.replace("key=\"scheme\"", "key=\"appearance.scheme\"");
    assert_eq!(saved(&renamed), ["appearance.scheme"]);
}

#[test]
fn two_states_cannot_share_a_saved_value() {
    let root = |line: &str| {
        STORE.replace(
            "component App:\n",
            &format!("component App:\n  state theme = \"\" {line}\n"),
        )
    };
    for line in ["persist key=\"scheme\"", "restore"] {
        let source = root(line);
        let source = match line {
            "restore" => source.replace("theme", "scheme"),
            _ => source,
        };
        let error = refused(&source);
        let other = if line == "restore" { "scheme" } else { "theme" };
        for name in [other, "appearance.scheme"] {
            assert!(error.message.contains(&format!("`{name}`")), "{error}");
        }
        let places = error.related.iter().map(|r| r.span.line);
        let mut lines: Vec<_> = places.chain([error.span.line]).collect();
        lines.sort_unstable();
        // The state of the store, the one of the root and the `store` line.
        assert_eq!(lines, [2, 7, 8], "{error:?}");
    }
}

#[test]
fn a_key_is_the_name_of_no_other_member() {
    for (member, kind) in [
        ("  state scheme = \"\"\n", "state"),
        ("  derive scheme = appearance.scheme\n", "derive"),
    ] {
        let source = STORE.replace("component App:\n", &format!("component App:\n{member}"));
        let error = refused(&source);
        assert!(
            error.message.ends_with(&format!("Rename the {kind}")),
            "{error}"
        );
        assert!(error.related.iter().any(|r| r.span.line == 7), "{error:?}");
    }
    let routes = "routes nav:\n  home \"/\" Home\n\ncomponent App:\n  state x = \"\" persist key=\"nav\"\n  view:\n    main:\n      outlet\n      text x\n\ncomponent Home:\n  view:\n    text \"Home\"\n";
    let error = refused(routes);
    assert!(error.message.ends_with("Rename the route table"), "{error}");
    assert!(error.related.iter().any(|r| r.span.line == 1), "{error:?}");
    // Two states can trade their names.
    let traded = "component App:\n  state a = 1 persist key=\"b\"\n  state b = \"\" persist key=\"a\"\n  view:\n    text `${a}${b}`\n";
    assert_eq!(saved(traded), ["b", "a"]);
}

#[test]
fn a_store_with_a_key_has_one_instance() {
    let twice = STORE.replace(
        "  store appearance = Appearance()\n",
        "  store appearance = Appearance()\n  store second = Appearance()\n",
    );
    let error = refused(&twice);
    for part in ["`appearance.scheme`", "`second.scheme`", "can be made once"] {
        assert!(error.message.contains(part), "{error}");
    }
    assert_store_line(&[("app.contract", &twice)], &error);
    let plain = twice.replace(" key=\"scheme\"", "");
    assert_eq!(saved(&plain), ["appearance.scheme", "second.scheme"]);
}

#[test]
fn a_key_is_a_state_name_after_persist() {
    for (line, says) in [
        ("restore key=\"scheme\"", "only as long as its window"),
        ("persist key=\"\"", "name of a state"),
        ("persist key=\"a/b\"", "name of a state"),
        ("persist key=\"@dial:hue\"", "name of a state"),
        ("persist key=\"a..b\"", "name of a state"),
        ("persist key=\"a-\"", "name of a state"),
    ] {
        let source = STORE.replace("persist key=\"scheme\"", line);
        let error = contract::compile(&source).err().unwrap();
        assert_eq!(error.id, "syntax-state-storage", "{line}: {error}");
        assert!(error.message.contains(says), "{line}: {error}");
    }
    assert_eq!(format_canonical(STORE).unwrap(), STORE);
}
