use exact_apple_tool::{simulator::simctl, Result};

/// What the app gave VoiceOver to say, in order.
pub fn announcements(device: &str, token: &str) -> Result<Vec<String>> {
    let post = format!("Exact status {token} post ");
    let log = simctl(&[
        "spawn",
        device,
        "log",
        "show",
        "--last",
        "30m",
        "--style",
        "compact",
        "--predicate",
        &format!("eventMessage BEGINSWITH \"{post}\""),
    ])?;
    Ok(log
        .lines()
        .filter_map(|line| Some(line.split_once(&post)?.1.to_owned()))
        .collect())
}
