use std::{
    fs,
    path::{Path, PathBuf},
};

/// Write the files under `heading` of `guide` into `app`, each named on its code fence. A fence
/// without a name shows a part of a file.
pub fn write(guide: &Path, heading: &str, app: &Path) {
    let text = fs::read_to_string(guide).unwrap();
    let start = format!("\n{heading}\n");
    assert_eq!(
        text.matches(&start).count(),
        1,
        "{} {heading}",
        guide.display()
    );
    let level = heading.split(' ').next().unwrap().len();
    let mut file: Option<(Option<PathBuf>, String)> = None;
    for line in text.split_once(&start).unwrap().1.lines() {
        if let Some((_, body)) = &mut file {
            if line != "```" {
                *body += line;
                body.push('\n');
                continue;
            }
            if let (Some(path), body) = file.take().unwrap() {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, body).unwrap();
            }
        } else if let Some(fence) = line.strip_prefix("```") {
            let name = fence.split_once(' ').map(|(_, name)| app.join(name));
            file = Some((name, String::new()));
        } else if line.starts_with('#') && line.split(' ').next().unwrap().len() <= level {
            break;
        }
    }
}
