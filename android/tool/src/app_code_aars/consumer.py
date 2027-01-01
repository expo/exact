
# Read each winner's metadata at the R8 version of this build, even on a cache hit.
input_file = Path(sys.argv[2])
for artifact in json.loads(input_file.read_bytes()):
    source = artifact["coordinate"]
    jars = {}
    try:
        for path in artifact["rules"]:
            member = source + "!/proguard.txt"
            add_rules(member, Path(path).read_bytes(), jars)
        for path in artifact["jars"]:
            member = source + "!/" + re.sub(r"^dep-\d+-", "", Path(path).name)
            with zipfile.ZipFile(path) as jar:
                metadata(jar, member, jars)
                jars[path] = path
                classes[path] = [n[:-6].replace("/", ".") for n in jar.namelist()
                                 if n.endswith(".class") and not n.startswith("META-INF/") and n != "module-info.class"]
    except (OSError, ValueError, zipfile.BadZipFile) as error:
        sys.exit(f"{member}: {error}. Rebuild the Kotlin dependencies.")
if refusals:
    sys.exit("\n".join(refusals))
for rule in rules:
    scope_filters(rule)
    rule["scope"] = list(rule["scope"])
paths = [*classes, *(p for p in sys.argv[3:] if Path(p).is_file())]
render(input_file.parent, dict(classes=classes, rules=rules), paths, kotlin_app=True)
