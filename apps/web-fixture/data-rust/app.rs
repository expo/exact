//! Web fixture compiled app code (`LLP 1279`).

#![deny(warnings)]

use exact_app::Error;

exact_app::export!(Letters: countLetters, countOtherLetters);

#[derive(Default)]
struct Letters;

fn count(text: &str, unit: u16) -> f64 {
    text.encode_utf16().filter(|&value| value == unit).count() as f64
}

impl Letters {
    async fn count_letters(&self, text: String) -> Result<f64, Error> {
        Ok(count(&text, 97))
    }

    async fn count_other_letters(&self, text: String) -> Result<f64, Error> {
        Ok(count(&text, 98))
    }
}
