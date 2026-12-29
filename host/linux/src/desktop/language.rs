//! The person's languages, which choose a translated app's table (LLP 1231.000 D30), and the clock
//! that they chose for the desktop.
use exact_core_engine::CoreEngine;
use exact_engine_api::Verdict;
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
        let region = tag.split('-').skip(1).find(|part| part.len() == 2);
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

fn regional(locale: &str, format: String, hours: Option<Hours>) -> String {
    match hours {
        Some(hours) if format.is_empty() => hours.name(locale),
        Some(hours) => hours.name(&format),
        None => format,
    }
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

/// Give a session the clock that the person chose, if its app can show it.
pub(crate) fn follow(engine: &mut CoreEngine, hours: Option<Hours>) -> Verdict {
    let plan = engine.plan();
    if plan.locale.is_none() && !reads_format_locale(plan) {
        return Verdict::Accepted;
    }
    let (locale, format, _) = posix_locales(false, env);
    engine.update_host_facts(|facts| facts.format_locale = regional(&locale, format, hours))
}

/// What a collection's engine knows as it opens.
#[cfg(feature = "origin")]
pub(super) fn launch(wall: &WallPoll, localized: bool, hours: Option<Hours>) -> Launch {
    let mut launch = wall.posix_launch(localized, env);
    if let Some(place) = &mut launch.place {
        let format = std::mem::take(&mut place.format_locale);
        place.format_locale = regional(&place.locale, format, hours);
    }
    launch
}

#[cfg(all(test, feature = "origin"))]
#[path = "../../tests/desktop/language.rs"]
pub(in crate::desktop) mod tests;
