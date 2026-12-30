//! The person's languages, which choose a translated app's table (LLP 1231.000 D30), and the clock
//! that they chose for the desktop.
use exact_core_engine::CoreEngine;
use exact_origin_state::time::{posix_locales, reads_format_locale};
#[cfg(feature = "origin")]
use exact_origin_state::time::{Launch, WallPoll};

/// The regions whose locales write a 12-hour clock in CLDR 44, but for `fr-CA`.
const TWELVE: &str =
    "AEAGALARASAUBBBDBHBMBNBOBSBTCACLCOCRCUCYDJDMDODZECEGEHERETFJFMGDGHGMGRGTGUGYHKHNIN\
IQJMJOKHKIKNKPKRKWKYLBLCLRLSLYMHMIMOMPMRMWMXMYNANINZOMPAPEPGPHPKPRPSPWPYQASASBSDSGSLSOSSSVSYSZTCTD\
TNTOTTTWUMUSUYVCVEVGVIVUWSYEZM";

/// The clock that a person chose in the desktop's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hours {
    Twelve,
    TwentyFour,
}

impl Hours {
    /// The locale `tag`, naming these hours unless it is known to have them.
    fn name(self, tag: &str) -> String {
        let mut parts = tag.split('-').skip(1).take_while(|part| part.len() > 1);
        let region = parts.find(|part| part.len() == 2);
        let own = region.map(|region| {
            let listed = TWELVE.as_bytes().chunks(2).any(|r| r == region.as_bytes());
            if listed && tag != "fr-CA" {
                Self::Twelve
            } else {
                Self::TwentyFour
            }
        });
        // A tag with an extension comes from the environment, which then has the last word.
        if own == Some(self) || tag.contains("-u-") {
            return tag.into();
        }
        let cycle = match self {
            Self::Twelve => "h12",
            Self::TwentyFour => "h23",
        };
        format!("{tag}-u-hc-{cycle}")
    }
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

/// The person's regional tag, which is never empty: `locale` stands in for a missing `format`.
fn regional(locale: &str, format: &str, hours: Option<Hours>) -> String {
    let tag = if format.is_empty() { locale } else { format };
    hours.map_or_else(|| tag.into(), |hours| hours.name(tag))
}

/// Give a session the person's languages before its first page opens.
pub(crate) fn tell<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>(
    engine: &mut CoreEngine<DATA, EDITS, ROUTES, SELECT>,
) {
    let localized = engine.plan().locale.is_some();
    let (locale, format, languages) = posix_locales(localized, env);
    engine.update_host_facts(|facts| {
        facts.preferred_languages = languages;
        facts.resolved_locale.clone_from(&locale);
        facts.locale = locale;
        facts.format_locale = format;
    });
}

/// The regional tag with the clock that the person chose; none when the app cannot show it or the
/// session has it.
fn news(engine: &CoreEngine, hours: Option<Hours>) -> Option<String> {
    let plan = engine.plan();
    if plan.locale.is_none() && !reads_format_locale(plan) {
        return None;
    }
    let (locale, format, _) = posix_locales(false, env);
    let tag = regional(&locale, &format, hours);
    let told = engine.host_facts();
    told.is_none_or(|facts| facts.format_locale != tag)
        .then_some(tag)
}

/// Give a session the clock that the person chose. True when it learned something, and must settle.
pub(crate) fn follow(engine: &mut CoreEngine, hours: Option<Hours>) -> bool {
    news(engine, hours).is_some_and(|tag| {
        engine.update_host_facts(|facts| facts.format_locale = tag);
        true
    })
}

/// As [`follow`], for a collection. `measured` runs the replies that wait, so only news calls it.
#[cfg(feature = "origin")]
pub(super) fn follow_collection(
    engine: &mut exact_engine_origin::Collecting,
    hours: Option<Hours>,
) -> bool {
    news(engine.engine(), hours).is_some_and(|tag| {
        engine.measured(|engine| engine.update_host_facts(|facts| facts.format_locale = tag));
        true
    })
}

/// What a collection's engine knows as it opens.
#[cfg(feature = "origin")]
pub(super) fn launch(wall: &WallPoll, localized: bool, hours: Option<Hours>) -> Launch {
    let mut launch = wall.posix_launch(localized, env);
    if let Some(place) = &mut launch.place {
        place.format_locale = regional(&place.locale, &place.format_locale, hours);
    }
    launch
}

#[cfg(all(test, feature = "origin"))]
#[path = "../../tests/desktop/language.rs"]
pub(in crate::desktop) mod tests;
