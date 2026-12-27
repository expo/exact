#[cfg(any(exact_native, exact_engine_development))]
use super::*;

/// What a secure field's typed value is recorded as.
pub(crate) const MASKED: &str = "•••";

#[cfg(any(exact_native, exact_engine_development))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SecureEdit {
    Text,
    Compound,
}

/// Compound key and composition payloads can supply several values.
#[cfg(any(exact_native, exact_engine_development))]
pub(crate) fn mask(event: &mut Event) -> SecureEdit {
    match event {
        Event::Text { text, .. }
        | Event::Paste { text, .. }
        | Event::Field {
            action: FieldAction::Change(text),
            ..
        } => {
            text.clear();
            return SecureEdit::Text;
        }
        #[cfg(not(any(exact_core_no_std, exact_core_product)))]
        Event::Key { key, .. } => key.clear(),
        Event::Shown { input, .. } => return mask(input),
        Event::Observed { record, value } => {
            record.value_offset = 0;
            record.value_count = 0;
            value.clear();
        }
        #[cfg(exact_native)]
        Event::Native { value, .. } => value.clear(),
        _ => {}
    }
    SecureEdit::Compound
}
