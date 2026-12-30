//! The files in a folder that a person chose, for GTK and Windows (LLP 1069.002 D5).
use std::path::{Path, PathBuf};

pub const MAX_FILES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Unreadable,
    TooMany,
}

/// The files that `accepts` takes at any depth, each with its path from the folder, in UTF-16 order.
/// Leaves out links, Windows junctions, folders inside that nobody may read and names that are not
/// text. Refuses a root without a name, such as `/` or `D:\`, because the paths begin with it.
pub fn files(
    root: &Path,
    accepts: impl Fn(&str) -> bool,
    stopped: impl Fn() -> bool,
) -> Result<Vec<(PathBuf, String)>, Refused> {
    let name = root.file_name().and_then(|n| n.to_str());
    let name = name.ok_or(Refused::Unreadable)?.to_owned();
    let mut files = Vec::new();
    let mut open = vec![(root.to_owned(), name)];
    while let Some((folder, parent)) = open.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(_) if folder == root => return Err(Refused::Unreadable),
            Err(why) => {
                eprintln!("A file input leaves out the folder `{parent}`: {why}");
                continue;
            }
        };
        for entry in entries {
            if stopped() {
                return Err(Refused::Unreadable);
            }
            let (kind, entry) = match entry.and_then(|entry| Ok((entry.file_type()?, entry))) {
                Ok(read) => read,
                Err(why) => {
                    eprintln!("A file input leaves out an entry of `{parent}`: {why}");
                    continue;
                }
            };
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                eprintln!("A file input leaves out {name:?} in `{parent}`: its name is not valid Unicode.");
                continue;
            };
            let place = (entry.path(), format!("{parent}/{name}"));
            // A junction, like a symbolic link, is neither a folder nor a file here.
            if kind.is_dir() {
                open.push(place);
            } else if kind.is_file() && accepts(name) {
                files.push(place);
                if files.len() > MAX_FILES {
                    return Err(Refused::TooMany);
                }
            }
        }
    }
    files.sort_by(|a, b| a.1.encode_utf16().cmp(b.1.encode_utf16()));
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(root: &Path) -> Vec<String> {
        let taken = files(root, |name| name.ends_with(".txt"), || false).unwrap();
        taken.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn a_folder_gives_its_matching_files_in_utf16_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes");
        std::fs::create_dir_all(root.join("b/c")).unwrap();
        // UTF-8 bytes would put the first name after the second.
        for file in [
            "😀.txt",
            "～.txt",
            "b/c/deep.txt",
            "a.txt",
            "Z.txt",
            "b/skip.png",
        ] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let expected = ["Z.txt", "a.txt", "b/c/deep.txt", "😀.txt", "～.txt"];
        assert_eq!(names(&root), expected.map(|name| format!("notes/{name}")));
        assert_eq!(files(&root, |_| false, || false), Ok(vec![]));
        assert_eq!(files(&root, |_| true, || true), Err(Refused::Unreadable));
    }

    #[test]
    fn a_folder_with_one_match_too_many_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..MAX_FILES {
            std::fs::File::create(dir.path().join(format!("{i}.txt"))).unwrap();
        }
        std::fs::File::create(dir.path().join("other.png")).unwrap();
        assert_eq!(names(dir.path()).len(), MAX_FILES);
        let all = files(dir.path(), |_| true, || false);
        assert_eq!(all, Err(Refused::TooMany));
    }

    #[test]
    fn a_link_never_leads_out_of_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("in"), dir.path().join("out"));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(root.join("own.txt"), "").unwrap();
        std::fs::write(outside.join("private.txt"), "").unwrap();
        let link = root.join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        // Unlike a symbolic link, a junction needs no privilege.
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &outside])
            .status()
            .unwrap()
            .success());
        assert!(link.join("private.txt").exists());
        assert_eq!(names(&root), ["in/own.txt"]);
    }
}
