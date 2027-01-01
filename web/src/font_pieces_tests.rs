use super::*;

const INTER: &[u8] = include_bytes!("../tests/fixtures/InterVariable.ttf");

fn characters(sfnt: &[u8]) -> BTreeSet<u32> {
    let font = FontRef::new(sfnt).unwrap();
    let (_, _, cmap) = font.cmap().unwrap().best_subtable().unwrap();
    let glyphs = cmap.iter().filter(|(_, glyph)| glyph.to_u32() != 0);
    glyphs.map(|(c, _)| c).collect()
}

/// Inter with only the characters that `keep` takes.
fn inter(keep: impl Fn(u32) -> bool) -> Vec<u8> {
    let font = FontRef::new(INTER).unwrap();
    let plan = Plan::new(
        &IntSet::empty(),
        &characters(INTER).into_iter().filter(|&c| keep(c)).collect(),
        &font,
        SubsetFlags::default(),
        &IntSet::empty(),
        &IntSet::all(),
        &IntSet::all(),
        &IntSet::empty(),
        &IntSet::empty(),
    );
    subset_font(&font, &plan).unwrap()
}

fn names(pieces: &[Piece]) -> Vec<&str> {
    pieces.iter().map(|piece| piece.name).collect()
}

fn covers(range: &str, c: u32) -> bool {
    range.split(',').any(|part| {
        let part = part.strip_prefix("U+").unwrap();
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let hex = |digits| u32::from_str_radix(digits, 16).unwrap();
        (hex(first)..=hex(last)).contains(&c)
    })
}

/// A browser takes the first file whose range names a character, so that file must have it.
#[test]
fn each_character_is_in_the_file_a_browser_asks() {
    let pieces = split(INTER).unwrap();
    let all = ["", "greek", "cyrillic", "other"];
    assert_eq!(names(&pieces), all);
    let have: Vec<_> = pieces.iter().map(|p| characters(&p.sfnt)).collect();
    for c in characters(INTER) {
        let asked = pieces.iter().position(|piece| covers(&piece.range, c));
        assert!(asked.is_some_and(|i| have[i].contains(&c)), "U+{c:04X}");
    }
    for (piece, have) in pieces.iter().zip(&have) {
        assert!(
            covers(&piece.range, 0x301) && have.contains(&0x301),
            "{}",
            piece.name
        );
    }
}

#[test]
fn a_few_characters_of_a_script_stay_in_the_first_file() {
    let greek = |c| c == 0x394 || c == 0x3c0;
    let latin = |c| c < 0x100;
    assert!(split(&inter(|c| latin(c) || greek(c))).is_none());

    let pieces = split(&inter(|c| {
        latin(c) || greek(c) || (0x410..0x450).contains(&c)
    }))
    .unwrap();
    assert_eq!(names(&pieces), ["", "cyrillic"]);
    let range = &pieces[0].range;
    assert!(covers(range, 0x394) && covers(range, 0x3c0), "{range}");
    let first = characters(&pieces[0].sfnt);
    assert!(first.contains(&0x394) && first.contains(&0x3c0));
}

#[test]
fn a_face_with_a_table_that_a_piece_would_lose_stays_whole() {
    let mut colored = INTER.to_vec();
    let at = colored.windows(4).position(|tag| tag == b"MVAR").unwrap();
    colored[at..at + 4].copy_from_slice(b"COLR");
    assert!(split(&colored).is_none());
}
