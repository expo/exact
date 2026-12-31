//! Where the pieces of a text's runs are. They follow the lines of the text in its
//! [`crate::GlyphLines`] row, for a renderer that draws what lies under the runs itself.
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use core::fmt::Write;

/// The piece holds the start or the end of its run, in the direction of reading.
pub const START: i32 = 1;
pub const END: i32 = 2;

/// Left, top, width and height from the corner of the text's box, in 1/64 of a point, and which ends of
/// its run it holds.
pub type Piece = [i32; 5];

/// The pieces of a run, by its node. A run comes before those in it.
pub type Run = (u32, Vec<Piece>);

/// Writes a line for each run after the lines of its text, as `node:left,top,width,height,ends;` with the
/// numbers of each piece.
pub fn append(wire: &mut String, runs: &[Run]) {
    for (nth, (node, pieces)) in runs.iter().enumerate() {
        let _ = write!(wire, "{}{node}:", if nth == 0 { "\n" } else { "" });
        for [left, top, width, height, ends] in pieces {
            let _ = write!(wire, "{left},{top},{width},{height},{ends};");
        }
        wire.push('\n');
    }
}

/// The runs after the lines of a text. None if they cannot be read.
pub fn read(wire: &str) -> Option<Vec<Run>> {
    if !wire.ends_with('\n') {
        return Some(vec![]);
    }
    let piece = |piece: &str| {
        let mut numbers = piece.split(',').map(|number| number.parse().ok());
        let mut next = || numbers.next()?;
        let piece = [next()?, next()?, next()?, next()?, next()?];
        numbers.next().is_none().then_some(piece)
    };
    let run = |line: &str| {
        let (node, pieces) = line.split_once(':')?;
        let pieces = pieces.split_terminator(';').map(piece);
        Some((node.parse().ok()?, pieces.collect::<Option<_>>()?))
    };
    wire.lines().skip(1).map(run).collect()
}

#[cfg(test)]
#[test]
fn boxes_of_runs_follow_the_lines_of_their_text() {
    use crate::exgl::{
        decode_base64, encode_base64, encode_v3, visit_run_fonts_base64, ExglDocument,
    };
    let text = ExglDocument { version: 3, source_text: "marked".into(), ..ExglDocument::default() };
    let lines = encode_base64(&encode_v3(&text));
    let runs = vec![
        (7, vec![[64, -8, 640, 1280, START], [0, 1272, 65, 1280, END]]),
        (9, vec![[0, 0, 1, 1, START | END]]),
        (u32::MAX, vec![]),
    ];
    let mut wire = lines.clone();
    append(&mut wire, &runs);
    assert_eq!(read(&wire), Some(runs));
    assert_eq!(decode_base64(&wire).unwrap(), text);
    assert!(visit_run_fonts_base64(&wire, |_, _| ()).is_ok());
    wire.clone_from(&lines);
    append(&mut wire, &[]);
    assert_eq!((&wire, read(&wire)), (&lines, Some(vec![])));
    for wrong in ["7", "x:", "7:1,2,3,4;", "7:1,2,3,4,5,6;", "7:1,2,3,4,;"] {
        assert_eq!(read(&format!("{lines}\n{wrong}\n")), None, "{wrong}");
    }
}
