//! The app's Swift providers run without a window or an app host.
use exact_op::Verdict;
use std::fs;

#[test]
#[ignore = "compiles and runs a Swift Testing target with Xcode"]
fn swift_module_test_uses_the_selected_adapter_and_a_fresh_store() {
    let app = tempfile::tempdir().unwrap();
    let write = |path: &str, source: &str| {
        let path = app.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    };
    write(
        "app.contract",
        r##"use lookup, WordReply from "local/words"
component App:
  resource word = lookup(id="1") as shape WordReply
  view:
    text word.id
"##,
    );
    write(
        "app.json",
        r##"{"app":{"name":"Words","id":"org.example.words"},"packages":["local/words"]}
"##,
    );
    write(
        "modules/words/apple/SDK/Lexicon/Package.swift",
        r##"// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "Lexicon", products: [.library(name: "Lexicon", targets: ["Lexicon"])],
                      targets: [.target(name: "Lexicon")])
"##,
    );
    write(
        "modules/words/apple/SDK/Lexicon/Sources/Lexicon/Store.swift",
        r##"public enum LookupError: Error { case missing }
"##,
    );
    write(
        "modules/words/apple/Words.swift",
        r##"import ExactAppModules
import struct ExactModules.CallContext
import Lexicon

final class WordsModule: ExactModule {
  var rows = [String: WordReply]()

  func insert(context: CallContext, args: LocalWords_InsertArgs) async throws -> Bool {
    rows[args.id] = WordReply(id: args.id, reading: nil)
    return true
  }

  func lookup(context: CallContext, args: LocalWords_LookupArgs) async throws -> WordReply {
    guard let row = rows[args.id] else { throw LookupError.missing }
    return row
  }
}
"##,
    );
    write(
        "modules/words/module.contract",
        r##"type WordReply = { id: string, reading: string? }
module:
  read lookup(id: string) -> WordReply
  async insert(id: string) -> boolean
"##,
    );
    let tests = "modules/words/tests/Words.swift";
    let guide = include_str!("../../../modules/AUTHORING.md");
    let section = guide.split_once("## Test a Swift provider").unwrap().1;
    let source = section
        .split_once("```swift\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    write(tests, source);
    let run = || {
        exact_cli::run(
            &["module".into(), "test".into(), "words".into()],
            app.path(),
        )
    };
    let passed = run();
    assert_eq!(passed.verdict, Verdict::Pass, "{:?}", passed.findings);
    assert_eq!(passed.result["tests"], 2);
    for test in ["nullableReading", "emptyStore"] {
        assert!(passed.text.contains(test), "{}", passed.text);
    }
    write(tests, &source.replace("reading", "omitted"));
    let missing = run();
    assert_ne!(missing.verdict, Verdict::Pass);
    assert!(
        missing.findings[0].message.contains("omitted"),
        "{:?}",
        missing.findings
    );

    write(
        "app.contract",
        "component App:\n  view:\n    text \"No calls\"\n",
    );
    let removed = run();
    assert!(
        removed.findings[0].message.contains("not selected"),
        "{:?}",
        removed.findings
    );
}
