//! Text functions over ICU4X's Unicode data. A product links the data of a function
//! only when its plan calls that function.
use alloc::{borrow::Cow, string::String};
use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};

/// A normalization form of UAX #15.
#[derive(Clone, Copy)]
pub enum Form {
    Nfc,
    Nfd,
    Nfkc,
    Nfkd,
}

impl Form {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "NFC" => Self::Nfc,
            "NFD" => Self::Nfd,
            "NFKC" => Self::Nfkc,
            "NFKD" => Self::Nfkd,
            _ => return None,
        })
    }
}

/// JavaScript's `normalize(form)`, or `None` when the result would pass `max_bytes` of
/// UTF-8 (LLP 1088 D2).
pub fn normalize(text: &str, form: Form, max_bytes: usize) -> Option<Cow<'_, str>> {
    if text.is_ascii() {
        return (text.len() <= max_bytes).then_some(Cow::Borrowed(text));
    }
    let composed = |n: ComposingNormalizerBorrowed<'static>| {
        collect_bounded(n.normalize_iter(text.chars()), max_bytes)
    };
    let decomposed = |n: DecomposingNormalizerBorrowed<'static>| {
        collect_bounded(n.normalize_iter(text.chars()), max_bytes)
    };
    match form {
        Form::Nfc => composed(ComposingNormalizerBorrowed::new_nfc()),
        Form::Nfkc => composed(ComposingNormalizerBorrowed::new_nfkc()),
        Form::Nfd => decomposed(DecomposingNormalizerBorrowed::new_nfd()),
        Form::Nfkd => decomposed(DecomposingNormalizerBorrowed::new_nfkd()),
    }
    .map(Cow::Owned)
}

fn collect_bounded(chars: impl Iterator<Item = char>, max_bytes: usize) -> Option<String> {
    let mut out = String::new();
    for c in chars {
        if out.len() + c.len_utf8() > max_bytes {
            return None;
        }
        out.push(c);
    }
    Some(out)
}
