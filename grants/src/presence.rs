//! A `secret.keep` line's presence policy (LLP 1133.010 D4, D10): the words
//! after the name that make the platform's keystore release the value only
//! after the person's check.
//!
//! ```text
//! secret.keep discord-token user-presence optional apple.orWatch android.strongBox
//! ```
//!
//! One policy word, then `optional`, then platform words, then `hold=`, each at
//! most once and in that order. The I/O grammar admits the name as it admits any
//! kept secret; the policy is read by the runner and the hosts that keep it.
//!
//! ```text
//! secret.keep totp.entries user-presence apple.accessible=whenUnlockedThisDeviceOnly hold=5m
//! ```
//!
//! `hold=` lets one unlock serve the name's reads for that long while the app
//! stays in the foreground (LLP 1172.009.000 D4).

/// The runner's own prefix for a presence name's occupancy and the host's
/// record of a move (LLP 1133.010 D4): no grant may name it.
pub const PRESENCE_PREFIX: &str = "exact.presence.";

/// Which check releases the value (D4's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Policy {
    /// Biometry or the device credential; survives a change of enrolment.
    UserPresence,
    /// Biometry only; survives a change of enrolment.
    BiometryAny,
    /// Biometry only; lost when enrolment changes.
    BiometryCurrentSet,
    /// The passcode, PIN, pattern or password only.
    DeviceCredential,
}

impl Policy {
    /// Every policy, in the order a refusal lists them.
    pub const ALL: [Policy; 4] = [
        Policy::UserPresence,
        Policy::BiometryAny,
        Policy::BiometryCurrentSet,
        Policy::DeviceCredential,
    ];

    /// The grant word.
    pub fn word(self) -> &'static str {
        match self {
            Policy::UserPresence => "user-presence",
            Policy::BiometryAny => "biometry-any",
            Policy::BiometryCurrentSet => "biometry-current-set",
            Policy::DeviceCredential => "device-credential",
        }
    }

    /// The policy a grant word names.
    pub fn from_word(word: &str) -> Option<Policy> {
        Policy::ALL.into_iter().find(|p| p.word() == word)
    }

    /// Whether the check may use biometry, so may need Face ID's permission.
    pub fn may_use_biometry(self) -> bool {
        self != Policy::DeviceCredential
    }
}

/// The platform words a presence line may carry after its policy (D10).
pub const PLATFORM_WORDS: [&str; 5] = [
    "apple.accessible=whenPasscodeSetThisDeviceOnly",
    "apple.accessible=whenUnlockedThisDeviceOnly",
    "apple.orWatch",
    "apple.orCompanion",
    "android.strongBox",
];

/// The longest `hold=` a grant may declare.
pub const HOLD_MAX_SECONDS: u32 = 5 * 60;

/// The platform words that `hold=` needs beside it, so the Keychain refuses
/// the name while the device is locked.
const HOLD_ACCESSIBLE: [&str; 2] = [
    "apple.accessible=whenPasscodeSetThisDeviceOnly",
    "apple.accessible=whenUnlockedThisDeviceOnly",
];

/// How long one unlock may serve a name's reads (`hold=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hold {
    /// The length in seconds, at most [`HOLD_MAX_SECONDS`].
    pub seconds: u32,
}

impl Hold {
    /// The grant word, in minutes when it is whole minutes.
    pub fn word(self) -> String {
        if self.seconds.is_multiple_of(60) {
            format!("hold={}m", self.seconds / 60)
        } else {
            format!("hold={}s", self.seconds)
        }
    }

    fn from_word(word: &str) -> Result<Option<Hold>, String> {
        let Some(value) = word.strip_prefix("hold=") else {
            return Ok(None);
        };
        let (digits, scale) = match value.as_bytes().last() {
            Some(b's') => (&value[..value.len() - 1], 1),
            Some(b'm') => (&value[..value.len() - 1], 60),
            _ => ("", 0),
        };
        let seconds = match digits.parse::<u32>() {
            Ok(n) if !digits.starts_with(['0', '+']) => n.checked_mul(scale),
            _ => None,
        };
        match seconds {
            Some(seconds) if seconds <= HOLD_MAX_SECONDS => Ok(Some(Hold { seconds })),
            Some(_) => Err(format!(
                "grant-policy-unknown: `{word}` is longer than {} minutes",
                HOLD_MAX_SECONDS / 60
            )),
            None => Err(format!(
                "grant-policy-unknown: `{word}`: write a whole number of seconds or minutes, as \
                 `hold=90s` or `hold=5m`"
            )),
        }
    }
}

/// A presence line's policy and words.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Presence {
    /// The check.
    pub policy: Policy,
    /// The person chooses whether the name is locked (`store.protect`).
    pub optional: bool,
    /// The platform words, as written.
    pub words: Vec<String>,
    /// How long one unlock may serve the name's reads, when the line declares it.
    pub hold: Option<Hold>,
}

impl Presence {
    /// The words after the name, as a line writes them.
    pub fn line_words(&self) -> String {
        let mut out = self.policy.word().to_string();
        if self.optional {
            out.push_str(" optional");
        }
        for word in &self.words {
            out.push(' ');
            out.push_str(word);
        }
        if let Some(hold) = self.hold {
            out.push(' ');
            out.push_str(&hold.word());
        }
        out
    }

    /// Whether the line carries `word`.
    pub fn has(&self, word: &str) -> bool {
        self.words.iter().any(|w| w == word)
    }
}

/// The first word of `presence` that the Apple Keychain store of `exact:secrets` cannot apply
/// (LLP 1172.009.000 D5): `optional`, which needs a person's choice the store does not ask
/// for, and the words that would let a watch or a companion device approve. `android.strongBox`
/// names Android's store and changes nothing on Apple.
pub fn apple_unapplied(presence: &Presence) -> Option<&str> {
    if presence.optional {
        return Some("optional");
    }
    presence
        .words
        .iter()
        .map(String::as_str)
        .find(|word| matches!(*word, "apple.orWatch" | "apple.orCompanion"))
}

/// Read the words after a `secret.keep` name: none is a plain secret, else
/// one policy, then `optional`, then platform words, then `hold=`. A refusal
/// starts with its code, `grant-policy-unknown`.
pub fn presence_words(words: &[&str]) -> Result<Option<Presence>, String> {
    let Some((first, rest)) = words.split_first() else {
        return Ok(None);
    };
    let Some(policy) = Policy::from_word(first) else {
        let why = if *first == "optional" {
            "`optional` needs a presence policy before it".to_string()
        } else if PLATFORM_WORDS.contains(first) {
            format!("`{first}`: a platform word needs a presence policy before it")
        } else {
            format!("`{first}` is not a presence policy")
        };
        return Err(format!(
            "grant-policy-unknown: {why}; write one of {} after the name, then `optional`, then platform words",
            Policy::ALL.map(Policy::word).join(", "),
        ));
    };
    let mut optional = false;
    let mut platform: Vec<String> = Vec::new();
    let mut hold: Option<Hold> = None;
    for word in rest {
        if hold.is_some() {
            return Err(format!(
                "grant-policy-unknown: `{word}` is out of order: `hold=` is the last word"
            ));
        }
        if let Some(read) = Hold::from_word(word)? {
            hold = Some(read);
        } else if *word == "optional" && !optional && platform.is_empty() {
            optional = true;
        } else if PLATFORM_WORDS.contains(word) {
            let key = word.split('=').next().unwrap_or(word);
            if platform.iter().any(|w| w.split('=').next() == Some(key)) {
                return Err(format!("grant-policy-unknown: `{key}` is written twice"));
            }
            platform.push((*word).to_string());
        } else if *word == "optional" || Policy::from_word(word).is_some() {
            return Err(format!(
                "grant-policy-unknown: `{word}` is out of order: one policy, then `optional`, then platform words"
            ));
        } else {
            return Err(format!(
                "grant-policy-unknown: `{word}` is not a presence word ({})",
                PLATFORM_WORDS.join(", ")
            ));
        }
    }
    if hold.is_some()
        && !platform
            .iter()
            .any(|w| HOLD_ACCESSIBLE.contains(&w.as_str()))
    {
        return Err(format!(
            "grant-policy-unknown: `hold=` needs `{}` or `{}` before it, so a locked device \
             refuses the name",
            HOLD_ACCESSIBLE[1], HOLD_ACCESSIBLE[0]
        ));
    }
    Ok(Some(Presence {
        policy,
        optional,
        words: platform,
        hold,
    }))
}

/// The presence policy of one `secret.keep` line, when it carries one; `None`
/// for any other line, or one that does not read.
pub fn line_presence(line: &str) -> Option<(&str, Presence)> {
    let mut words = line.split_whitespace();
    if words.next()? != "secret.keep" {
        return None;
    }
    let name = words.next()?;
    let rest: Vec<&str> = words.collect();
    presence_words(&rest).ok().flatten().map(|p| (name, p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GrantSet;

    #[test]
    fn a_policy_line_admits_its_name_and_reads_its_words_in_order() {
        let set = GrantSet::parse(
            "secret.keep token user-presence optional apple.orWatch android.strongBox\nsecret.keep plain",
        )
       .unwrap();
        assert_eq!(set.kept_secrets(), ["plain", "token"]);
        let (name, presence) = line_presence(
            "secret.keep token user-presence optional apple.orWatch android.strongBox",
        )
        .unwrap();
        assert_eq!(name, "token");
        assert_eq!(presence.policy, Policy::UserPresence);
        assert!(presence.optional);
        assert_eq!(presence.words, ["apple.orWatch", "android.strongBox"]);
        assert_eq!(
            presence.line_words(),
            "user-presence optional apple.orWatch android.strongBox"
        );
        for policy in Policy::ALL {
            let line = format!("secret.keep a {}", policy.word());
            assert_eq!(line_presence(&line).unwrap().1.policy, policy);
            assert!(GrantSet::parse(&line).is_ok(), "{line}");
        }
        assert!(line_presence("secret.keep plain").is_none());
    }

    #[test]
    fn each_bad_policy_line_is_refused_by_its_code() {
        for (line, says) in [
            ("secret.keep a face-id", "`face-id` is not a presence policy"),
            ("secret.keep a optional", "`optional` needs a presence policy"),
            (
                "secret.keep a apple.orWatch",
                "a platform word needs a presence policy",
            ),
            (
                "secret.keep a user-presence apple.orWatch optional",
                "`optional` is out of order",
            ),
            (
                "secret.keep a user-presence biometry-any",
                "`biometry-any` is out of order",
            ),
            (
                "secret.keep a user-presence optional optional",
                "`optional` is out of order",
            ),
            (
                "secret.keep a user-presence apple.orWatch apple.orWatch",
                "`apple.orWatch` is written twice",
            ),
            (
                "secret.keep a user-presence apple.accessible=whenPasscodeSetThisDeviceOnly apple.accessible=whenUnlockedThisDeviceOnly",
                "`apple.accessible` is written twice",
            ),
            (
                "secret.keep a user-presence apple.accessible=always",
                "`apple.accessible=always` is not a presence word",
            ),
        ] {
            let error = GrantSet::parse(line).unwrap_err();
            assert!(
                error.contains("grant-policy-unknown") && error.contains(says),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn apple_applies_a_policy_and_its_accessibility_but_not_a_choice_or_another_device() {
        let unapplied = |words: &str| {
            let words: Vec<&str> = words.split_whitespace().collect();
            let presence = presence_words(&words).unwrap().unwrap();
            apple_unapplied(&presence).map(str::to_owned)
        };
        for applied in [
            "user-presence",
            "biometry-any",
            "biometry-current-set",
            "device-credential",
            "biometry-current-set apple.accessible=whenPasscodeSetThisDeviceOnly",
            "user-presence android.strongBox",
        ] {
            assert_eq!(unapplied(applied), None, "{applied}");
        }
        for (words, word) in [
            ("user-presence optional", "optional"),
            ("user-presence apple.orWatch", "apple.orWatch"),
            ("biometry-any apple.orCompanion", "apple.orCompanion"),
        ] {
            assert_eq!(unapplied(words).as_deref(), Some(word), "{words}");
        }
    }

    #[test]
    fn a_hold_is_the_last_word_at_most_five_minutes_and_needs_a_locked_device_refusal() {
        let unlocked = "apple.accessible=whenUnlockedThisDeviceOnly";
        let passcode = "apple.accessible=whenPasscodeSetThisDeviceOnly";
        for (words, seconds, written) in [
            (format!("user-presence {unlocked} hold=5m"), 300, "hold=5m"),
            (format!("biometry-any {passcode} hold=90s"), 90, "hold=90s"),
            (
                format!("user-presence {unlocked} hold=120s"),
                120,
                "hold=2m",
            ),
            (
                format!("device-credential {unlocked} hold=1s"),
                1,
                "hold=1s",
            ),
        ] {
            let line = format!("secret.keep totp.entries {words}");
            assert!(GrantSet::parse(&line).is_ok(), "{line}");
            let (_, presence) = line_presence(&line).unwrap();
            assert_eq!(presence.hold, Some(Hold { seconds }), "{line}");
            assert!(presence.line_words().ends_with(written), "{line}");
        }
        assert_eq!(
            line_presence(&format!("secret.keep a user-presence {unlocked}"))
                .unwrap()
                .1
                .hold,
            None
        );
        for (words, says) in [
            (
                format!("user-presence {unlocked} hold=6m"),
                "longer than 5 minutes",
            ),
            (
                format!("user-presence {unlocked} hold=301s"),
                "longer than 5 minutes",
            ),
            (
                format!("user-presence {unlocked} hold=0s"),
                "a whole number",
            ),
            (
                format!("user-presence {unlocked} hold=05m"),
                "a whole number",
            ),
            (format!("user-presence {unlocked} hold=5"), "a whole number"),
            (
                format!("user-presence {unlocked} hold=5h"),
                "a whole number",
            ),
            (format!("user-presence {unlocked} hold=m"), "a whole number"),
            (
                format!("user-presence {unlocked} hold=+5m"),
                "a whole number",
            ),
            (
                format!("user-presence {unlocked} hold=99999999999m"),
                "a whole number",
            ),
            ("user-presence hold=5m".to_string(), "`hold=` needs"),
            (
                "user-presence apple.orWatch hold=5m".to_string(),
                "`hold=` needs",
            ),
            (
                format!("user-presence hold=5m {unlocked}"),
                "`hold=` is the last word",
            ),
            (
                format!("user-presence {unlocked} hold=5m hold=1m"),
                "`hold=` is the last word",
            ),
            (
                format!("user-presence {unlocked} hold=5m optional"),
                "`hold=` is the last word",
            ),
            ("hold=5m".to_string(), "`hold=5m` is not a presence policy"),
        ] {
            let line = format!("secret.keep a {words}");
            let error = GrantSet::parse(&line).unwrap_err();
            assert!(
                error.contains("grant-policy-unknown") && error.contains(says),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn no_grant_names_the_runners_presence_prefix() {
        let error = GrantSet::parse("secret.keep exact.presence.token").unwrap_err();
        assert!(error.contains("the runner's own"), "{error}");
    }
}
