//! Fixed text in bundled image and sound paths.

/// A piece of a built path: fixed text, or a hole any text fills.
#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Piece {
    Text(String),
    Hole,
}

/// `piece` after `out`'s last, merged with it when both are text or both
/// holes.
pub(crate) fn push(out: &mut Vec<Piece>, piece: Piece) {
    match (out.last_mut(), piece) {
        (Some(Piece::Text(prior)), Piece::Text(text)) => prior.push_str(&text),
        (Some(Piece::Hole), Piece::Hole) => {}
        (_, piece) => out.push(piece),
    }
}

/// Whether some filling of the holes makes `path`: each fixed piece in
/// order, the first at its start when no hole leads, the last at its end.
/// The pieces alternate, as [`push`] keeps them.
pub(crate) fn fits(pieces: &[Piece], path: &str) -> bool {
    let mut rest = path;
    let mut open = false;
    let last = pieces.len() - 1;
    for (i, piece) in pieces.iter().enumerate() {
        let Piece::Text(text) = piece else {
            open = true;
            continue;
        };
        let text = text.as_str();
        if i == last {
            return if open {
                rest.ends_with(text)
            } else {
                rest == text
            };
        }
        match (open, rest.find(text)) {
            (false, _) if rest.starts_with(text) => rest = &rest[text.len()..],
            (true, Some(at)) => rest = &rest[at + text.len()..],
            _ => return false,
        }
        open = false;
    }
    true
}
