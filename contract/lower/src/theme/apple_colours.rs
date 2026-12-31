//! Apple class colours admitted in a plan literal (LLP 1009 D3).
const COMMON: &[&str] = &[
    "blackColor",
    "blueColor",
    "brownColor",
    "clearColor",
    "cyanColor",
    "darkGrayColor",
    "grayColor",
    "greenColor",
    "labelColor",
    "lightGrayColor",
    "linkColor",
    "magentaColor",
    "orangeColor",
    "placeholderTextColor",
    "purpleColor",
    "quaternaryLabelColor",
    "quaternarySystemFillColor",
    "redColor",
    "secondaryLabelColor",
    "secondarySystemFillColor",
    "separatorColor",
    "systemBlueColor",
    "systemBrownColor",
    "systemCyanColor",
    "systemFillColor",
    "systemGrayColor",
    "systemGreenColor",
    "systemIndigoColor",
    "systemMintColor",
    "systemOrangeColor",
    "systemPinkColor",
    "systemPurpleColor",
    "systemRedColor",
    "systemTealColor",
    "systemYellowColor",
    "tertiaryLabelColor",
    "tertiarySystemFillColor",
    "underPageBackgroundColor",
    "whiteColor",
    "yellowColor",
];

const IOS: &[&str] = &[
    "darkTextColor",
    "groupTableViewBackgroundColor",
    "lightTextColor",
    "opaqueSeparatorColor",
    "scrollViewTexturedBackgroundColor",
    "secondarySystemBackgroundColor",
    "secondarySystemGroupedBackgroundColor",
    "systemBackgroundColor",
    "systemGray2Color",
    "systemGray3Color",
    "systemGray4Color",
    "systemGray5Color",
    "systemGray6Color",
    "systemGroupedBackgroundColor",
    "tertiarySystemBackgroundColor",
    "tertiarySystemGroupedBackgroundColor",
    "tintColor",
    "viewFlipsideBackgroundColor",
];

const MACOS: &[&str] = &[
    "alternateSelectedControlColor",
    "alternateSelectedControlTextColor",
    "controlAccentColor",
    "controlBackgroundColor",
    "controlColor",
    "controlDarkShadowColor",
    "controlHighlightColor",
    "controlLightHighlightColor",
    "controlShadowColor",
    "controlTextColor",
    "disabledControlTextColor",
    "findHighlightColor",
    "gridColor",
    "headerColor",
    "headerTextColor",
    "highlightColor",
    "keyboardFocusIndicatorColor",
    "knobColor",
    "quinaryLabelColor",
    "quinarySystemFillColor",
    "scrollBarColor",
    "scrubberTexturedBackgroundColor",
    "secondarySelectedControlColor",
    "selectedContentBackgroundColor",
    "selectedControlColor",
    "selectedControlTextColor",
    "selectedKnobColor",
    "selectedMenuItemColor",
    "selectedMenuItemTextColor",
    "selectedTextBackgroundColor",
    "selectedTextColor",
    "shadowColor",
    "textBackgroundColor",
    "textColor",
    "textInsertionPointColor",
    "unemphasizedSelectedContentBackgroundColor",
    "unemphasizedSelectedTextBackgroundColor",
    "unemphasizedSelectedTextColor",
    "windowBackgroundColor",
    "windowFrameColor",
    "windowFrameTextColor",
];

/// Check the names before the fallback, including calls inside a gradient.
/// The row or token parser diagnoses malformed calls and asset names.
pub(crate) fn refusal(text: &str) -> Option<String> {
    for rest in text.split("-exact-platform-color(").skip(1) {
        let mut args = exact_motion::word::split_top_level(rest, ',').peekable();
        while let Some(part) = args.next() {
            if args.peek().is_none() {
                break;
            }
            let Some((host, name)) = part.trim().split_once(char::is_whitespace) else {
                break;
            };
            let (class, extra, other, other_host) = match host {
                "ios" => ("UIColor", IOS, MACOS, "macos"),
                "macos" => ("NSColor", MACOS, IOS, "ios"),
                "web" => continue,
                _ => break,
            };
            let name = name.trim();
            if name.starts_with("named:") || COMMON.contains(&name) || extra.contains(&name) {
                continue;
            }
            if other.contains(&name) {
                return Some(format!(
                    "Unknown {class} colour `{name}`. Did you mean `{other_host} {name}`?"
                ));
            }
            if name.len() > 128 {
                return Some(format!(
                    "Unknown {class} colour. Use a class colour such as `systemTealColor`."
                ));
            }
            let choices = COMMON.iter().chain(extra);
            let closest =
                choices.min_by_key(|candidate| contract_syntax::edit_distance(name, candidate))?;
            return Some(format!(
                "Unknown {class} colour `{name}`. Did you mean `{closest}`?"
            ));
        }
    }
    None
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn class_colours_match_the_apple_sdks() {
    use std::collections::BTreeSet;
    for (sdk, framework, headers, class, extra) in [
        (
            "iphoneos",
            "UIKit",
            &["UIColor", "UIInterface"][..],
            "UIColor",
            IOS,
        ),
        ("macosx", "AppKit", &["NSColor"][..], "NSColor", MACOS),
    ] {
        let output = std::process::Command::new("xcrun")
            .args(["--sdk", sdk, "--show-sdk-path"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let root = String::from_utf8(output.stdout).unwrap();
        let mut declared = BTreeSet::new();
        for header in headers {
            let file = format!(
                "{}/System/Library/Frameworks/{framework}.framework/Headers/{header}.h",
                root.trim()
            );
            let text = std::fs::read_to_string(file).unwrap();
            for line in text
                .lines()
                .filter(|line| line.starts_with("@property") && line.contains("(class,"))
            {
                if let Some((_, tail)) = line.split_once(&format!("{class} *")) {
                    let name = tail
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .next()
                        .unwrap();
                    if name.ends_with("Color") {
                        declared.insert(name.to_owned());
                    }
                }
            }
        }
        assert_eq!(
            declared,
            COMMON.iter().chain(extra).map(|s| s.to_string()).collect(),
            "{class}"
        );
    }
}
