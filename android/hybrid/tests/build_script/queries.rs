use super::BUILD;

#[cfg(unix)]
#[test]
fn rust_query_services_link_only_for_their_grants() {
    let providers = include_str!("../../provider-flags.sh")
        .split_once("has_inputs=")
        .unwrap()
        .0;
    let queries = include_str!("../../rust-queries.sh");
    let part = |start: &str, end: &str| {
        let tail = &BUILD[BUILD.find(start).expect(start)..];
        &tail[..tail.find(end).expect(end)]
    };
    let secrets = part("has_app_secrets=0", "app_http=$has_app_http");
    let flags = part(
        "rustflags=\"--cfg exact_android_canvas",
        "\nlink_extra_flags=",
    );
    let sources = part(
        "if [ \"$rust_queries\" = 1 ]; then\n    if [ \"$query_files\"",
        "if [ \"$has_app_upload\"",
    );
    let probe = format!(
        r#"set -e
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
storage=$stage
host_dir=host
installed=0
app_ibc=0
delivery_assets() {{ :; }}
{providers}
printf 'rust_queries=1\napp_secrets=%s\nquery_files=%s\n' "$1" "$2" > "$stage/providers.meta"
set --
{queries}
{secrets}
{flags}
{sources}
echo "$@"
echo "$rustflags"
cat "$stage/jni.map"
"#
    );
    for secrets in [false, true] {
        for files in [false, true] {
            let out = std::process::Command::new("/bin/sh")
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap())
                .args([
                    "-c",
                    &probe,
                    "query",
                    &u8::from(secrets).to_string(),
                    &u8::from(files).to_string(),
                ])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let linked = String::from_utf8(out.stdout).unwrap();
            for (name, expected) in [
                ("--cfg exact_rust_sources", true),
                ("Java_exact_android_RustSources_*;", true),
                ("QueryFolders.kt", files),
                ("QueryFoldersStub.kt", !files),
                ("--cfg exact_query_files", files),
                ("KeptSecrets.kt", secrets),
                ("KeptSecretsStub.kt", !secrets),
                ("--cfg exact_app_secrets", secrets),
                ("Java_exact_android_KeptSecretsNative_install;", secrets),
            ] {
                assert_eq!(
                    linked.contains(name),
                    expected,
                    "{name} secrets={secrets} files={files}\n{linked}"
                );
            }
        }
    }
}
