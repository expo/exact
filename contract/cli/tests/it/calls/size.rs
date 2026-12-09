//! An action whose calls would expand past 1,024 statements is refused
//! with the size it would reach, the statements it holds itself and what
//! its calls of each action hold.

use super::says;

#[test]
fn an_action_that_grows_past_the_bound_is_refused_before_it_is_built() {
    // Each action calls the next twice: 2^12 copies of the last, were they
    // built.
    let mut src = String::from("component App\n  state n = 0\n  action a12\n    n = n + 1\n");
    for i in (0..12).rev() {
        src += &format!("  action a{i}\n    a{}()\n    a{}()\n", i + 1, i + 1);
    }
    src += "  view\n    button press=a0 testId=\"go\"\n      text \"go\"\n";
    // `a3` is the first, in declaration order, whose expansion passes the
    // bound: it would hold 1,534 statements (`a4`'s 766, twice, and its two
    // calls). `a2`, `a1` and `a0` are refused too, each naming its own
    // callee.
    says(
        &src,
        "syntax-call-size",
        "`a3` grows to 1534 statements as its calls expand, past the 1024 one action may hold, at this call of `a12`: an action and every action it calls are one body, each call a copy of its callee. Of those, `a3` holds 2 itself, and its 2 calls of `a4` 1532 (766 each). Call the actions that hold the most from fewer places, passing what differs as arguments",
    );
}

/// `go` holds `pad` assignments and `sites` arms, each calling `helper(i)`:
/// two statements an arm, then three a copy of `helper` (its parameter's
/// `let`, an assignment and a call) and two a copy of `inner`. It expands
/// to 7 × `sites` + `pad` statements.
fn copied(sites: usize, pad: usize) -> String {
    let mut src = String::from(
        "component App\n  state n = 0\n  state m = 0\n  action inner\n    m = 1\n    m = 2\n  action helper(v: number)\n    n = v\n    inner()\n  action go\n",
    );
    src += &"    n = 0\n".repeat(pad);
    for i in 0..sites {
        src += &format!("    if n == {i}\n      helper({i})\n");
    }
    src + "  view\n    button press=go testId=\"go\"\n      text \"go\"\n"
}

#[test]
fn the_refusal_counts_every_copy_as_expansion_does() {
    contract::compile(&copied(146, 2)).unwrap_or_else(|e| panic!("1,024 fits: {e}"));
    says(
        &copied(146, 3),
        "syntax-call-size",
        "`go` grows to 1025 statements as its calls expand, past the 1024 one action may hold, at this call of `inner`: an action and every action it calls are one body, each call a copy of its callee. Of those, `go` holds 295 itself, and its 146 calls of `helper` 730 (5 each). Call the actions that hold the most from fewer places, passing what differs as arguments",
    );
    // A helper called from 200 places is 200 copies of it.
    let mut src = String::from("component App\n  state n = 0\n  action helper\n");
    src += &"    n = n + 1\n".repeat(5);
    src += "  action go\n";
    src += &"    helper()\n".repeat(200);
    says(
        &format!("{src}  view\n    button press=go testId=\"go\"\n      text \"go\"\n"),
        "syntax-call-size",
        "`go` grows to 1200 statements as its calls expand, past the 1024 one action may hold, at this call of `helper`: an action and every action it calls are one body, each call a copy of its callee. Of those, `go` holds 200 itself, and its 200 calls of `helper` 1000 (5 each). Call the actions that hold the most from fewer places, passing what differs as arguments",
    );
}

#[test]
fn a_prop_call_counts_its_owners_action_and_the_callers_own_calls() {
    // `Row` is used twice; each use's lifted `tap` is the same refusal. Its
    // own `archive` is another action of the same name.
    let mut src = String::from("component App\n  state n = 0\n  action archive\n");
    src += &"    n = n + 1\n".repeat(30);
    src += "  view\n    Row(go=archive)\n    Row(go=archive)\n\ncomponent Row\n  props\n    go: action\n  state m = 0\n  action archive\n";
    src += &"    m = m + 1\n".repeat(5);
    src += "  action tap\n    archive()\n";
    src += &"    go()\n".repeat(40);
    src += "  view\n    button press=tap testId=\"go\"\n      text \"go\"\n";
    says(
        &src,
        "syntax-call-size",
        "`tap` grows to 1246 statements as its calls expand, past the 1024 one action may hold, at this call of `archive`: an action and every action it calls are one body, each call a copy of its callee. Of those, `tap` holds 41 itself, its 40 calls of `archive` (the first at line 50) 1200 (30 each), and its call of `archive` (at line 49) 5. Call the actions that hold the most from fewer places, passing what differs as arguments",
    );
}

#[test]
fn a_total_past_64_bits_is_exact_and_a_fourth_callee_is_one_other() {
    // Each of 64 actions calls the next twice: `a0` would hold 2^65 - 2.
    let mut src = String::from("component App\n  state n = 0\n");
    for i in 0..63 {
        src += &format!("  action a{i}\n    a{}()\n    a{}()\n", i + 1, i + 1);
    }
    src +=
        "  action a63\n    n = 1\n  view\n    button press=a0 testId=\"go\"\n      text \"go\"\n";
    says(
        &src,
        "syntax-call-size",
        "`a0` grows to 27670116110564327422 statements as its calls expand, past the 1024 one action may hold, at this call of `a59`: an action and every action it calls are one body, each call a copy of its callee. Of those, `a0` holds 2 itself, and its 2 calls of `a1` 27670116110564327420 (13835058055282163710 each). Call the actions that hold the most from fewer places, passing what differs as arguments",
    );
    let mut src = String::from("component App\n  state n = 0\n");
    for name in ["a", "b", "c", "d"] {
        src += &format!("  action {name}\n    n = 1\n");
    }
    src += "  action go\n";
    src += &"    n = 2\n".repeat(1020);
    src += "    a()\n    b()\n    c()\n    d()\n";
    says(
        &format!("{src}  view\n    button press=go testId=\"go\"\n      text \"go\"\n"),
        "syntax-call-size",
        "`go` grows to 1028 statements as its calls expand, past the 1024 one action may hold, at this call of `a`: an action and every action it calls are one body, each call a copy of its callee. Of those, `go` holds 1024 itself, its call of `a` 1, its call of `b` 1, its call of `c` 1, and its calls of one other action 1. Call the actions that hold the most from fewer places, passing what differs as arguments",
    );
}
