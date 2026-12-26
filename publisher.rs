fn main() {
    let mut args = std::env::args_os().skip(1);
    let app = args.next().expect("app").into();
    let out = args.next().expect("output").into();
    let mode = args.next().expect("release or dev");
    assert!(mode == "dev" || mode == "release");
    assert!(args.next().is_none());
    let result = exact_static_web::build_with_cold_entries(
        &exact_static_web::Build { app, out, development: mode == "dev", fragment: None },
        exact_static_web::ColdEntries::Automatic,
    );
    if result.exit_code != 0 {
        eprintln!("{}", result.text);
        std::process::exit(result.exit_code);
    }
}
