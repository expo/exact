//! Print one Android canvas vector per input SVG, in argument order.
use contract_lower::icons::current_color_symbol;
use exact_android_symbols::encode_symbol;
use std::{env, fs, path::Path, process::ExitCode};

fn vector(file: &Path) -> Result<String, String> {
    let svg = fs::read_to_string(file).map_err(|err| err.to_string())?;
    let symbol = current_color_symbol(&svg)?;
    encode_symbol(&symbol).ok_or_else(|| "invalid vector path".to_owned())
}

fn main() -> ExitCode {
    let files = env::args_os().skip(1);
    if files.len() == 0 {
        eprintln!("usage: exact-android-symbols <template.svg> ...");
        return ExitCode::from(2);
    }
    // Print nothing unless every file encodes.
    let mut vectors = String::new();
    for file in files {
        let file = Path::new(&file);
        match vector(file) {
            Ok(spec) => vectors += &(spec + "\n"),
            Err(error) => {
                eprintln!("{}: {error}", file.display());
                return ExitCode::FAILURE;
            }
        }
    }
    print!("{vectors}");
    ExitCode::SUCCESS
}
