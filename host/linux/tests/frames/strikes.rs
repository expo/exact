//! A strike keeps the colour, place and thickness of the box that draws it, over words of any look
//! (CSS Text Decoration 3 §2).
use super::underlines::{lines, lowest, nested, underline};
use super::*;
use std::collections::BTreeSet;

const GREEN: &str = "text-decoration=\"line-through #00ff00\"";
const BLUE: &str = "text-decoration=\"line-through #0000ff\"";

/// The rows of a line, and its first and last column. Panics where a row has a gap.
fn bar(pixels: &[(usize, usize)], of: &str) -> (BTreeSet<usize>, [usize; 2]) {
    let rows: BTreeSet<_> = pixels.iter().map(|at| at.1).collect();
    let columns: BTreeSet<_> = pixels.iter().map(|at| at.0).collect();
    let ends = [columns.first(), columns.last()].map(|x| *x.unwrap_or_else(|| panic!("{of}")));
    assert_eq!(
        pixels.len(),
        rows.len() * (ends[1] + 1 - ends[0]),
        "a gap in {of}"
    );
    (rows, ends)
}

#[test]
fn seeded_a_strike_is_one_bar_over_words_of_another_look() {
    for scale in [1., 1.25, 2.] {
        let (wanted, _) = bar(
            &lines(&nested(GREEN, "font-size=19"), scale)[0],
            "the strike",
        );
        for inner in [
            "font-size=10",
            "font-size=32",
            "font-weight=800",
            "font-family=\"monospace\" font-size=14",
            "font-size=32 color=\"#ff8080\"",
        ] {
            let [green, _] = lines(&nested(GREEN, inner), scale);
            let (rows, [left, right]) = bar(&green, inner);
            assert_eq!(rows.len(), wanted.len(), "{inner} at {scale}");
            assert!(right - left > (80. * scale) as usize, "{inner} at {scale}");
        }
    }
    // A larger word has the baseline of the line, and so has the strike.
    let baseline = |inner: &str| {
        let green = lines(&nested(&underline("#00ff00", "0px"), inner), 1.);
        bar(&green[0], inner).0
    };
    let strike = |inner: &str| bar(&lines(&nested(GREEN, inner), 1.)[0], inner).0;
    let above = |inner: &str| baseline(inner).first().unwrap() - strike(inner).first().unwrap();
    assert_eq!(above("font-size=32"), above("font-size=10"));
}

#[test]
fn seeded_a_strike_without_a_colour_has_that_of_the_letters_of_its_box() {
    let strike = "text-decoration=\"line-through\"";
    for inner in ["color=\"#ff0000\"", "color=\"#ff0000\" font-size=12"] {
        let bars = ["text", "column", "button appearance=\"none\""].map(|owner| {
            let view = format!(
                "      {owner} color=\"#00ff00\" {strike}:\n        text \"HHHHH\" {inner}\n"
            );
            bar(&lines(&view, 1.)[0], &view)
        });
        assert_eq!(bars[0], bars[1], "{inner}");
        // The button has its own place in the column.
        let size =
            |(rows, [left, right]): &(BTreeSet<usize>, [usize; 2])| (rows.len(), right - left);
        assert_eq!(size(&bars[0]), size(&bars[2]), "{inner}");
    }
    // A strike that does not show hides no letters.
    let clear = |line: &str| {
        lines(
            &format!("      text \"HHHHH\" color=\"#00ff00\" {line}\n"),
            1.,
        )
    };
    assert_eq!(
        clear("text-decoration=\"line-through #ff000000\""),
        clear("")
    );
}

#[test]
fn seeded_each_strike_and_underline_around_a_word_shows() {
    let small = format!("font-size=10 {BLUE}");
    let [green, blue] = lines(&nested(GREEN, &small), 1.);
    let (green, blue) = (bar(&green, "the outer strike"), bar(&blue, "the inner one"));
    assert!(green.1[0] < blue.1[0] && blue.1[1] < green.1[1]);

    // The strike covers an underline that stands in its place.
    let around = |offset: &str| lines(&nested(GREEN, &underline("#0000ff", offset)), 1.);
    let [alone, below] = around("4px");
    bar(&alone, "a strike over an underline");
    assert!(lowest(&below) > 20);
    let crossed = ["-5px", "-6px", "-7px"].map(around);
    assert!(crossed.iter().all(|[green, _]| *green == alone));
    assert!(crossed.iter().any(|[_, blue]| blue.is_empty()));

    // An underline around the strike goes on below it.
    let [under, _] = lines(&nested(&underline("#00ff00", "4px"), ""), 1.);
    let [both, struck] = lines(&nested(&underline("#00ff00", "4px"), BLUE), 1.);
    assert_eq!(both, under);
    bar(&struck, "a strike in an underlined text");
}

#[test]
fn seeded_a_strike_goes_on_in_each_line_of_a_wrapped_text() {
    let text = format!("      text width=90 line-height=\"40px\" {GREEN}:\n        text \"HHH HHH \"\n        text \"HHH\" font-size=12\n");
    let [green, _] = lines(&text, 1.);
    let (first, second): (Vec<_>, Vec<_>) = green.iter().partition(|at| at.1 < 40);
    let (first, second) = (
        bar(&first, "the first line"),
        bar(&second, "the second line"),
    );
    let next = first.0.iter().map(|y| y + 40).collect();
    assert_eq!(second.0, next);
    assert!(second.1[1] > first.1[1] + 20);
}

#[test]
fn seeded_a_box_out_of_the_flow_shows_its_own_strike_alone() {
    let inside = |line: &str, own: &str| {
        let view = format!("      column position=\"relative\" {line}:\n        text \"HHHHH\" position=\"absolute\" {own}\n");
        lines(&view, 1.)
    };
    assert_eq!(inside(GREEN, BLUE), inside("", BLUE));
    assert_eq!(inside(GREEN, "")[0], []);
}
