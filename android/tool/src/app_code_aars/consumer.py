
# Kotlin stages its dependency JARs before the Android merge chooses the winning versions.
# Read each winner's embedded metadata at the R8 version of this build, even on a cache hit.
input_file = Path(sys.argv[2])
for artifact in json.loads(input_file.read_bytes()):
    source = artifact["coordinate"]
    jars = {}
    for path in artifact["rules"]:
        add_rules(source + "!/proguard.txt", Path(path).read_bytes(), jars)
    for path in artifact["jars"]:
        member = source + "!/" + Path(path).name
        with zipfile.ZipFile(path) as jar:
            metadata(jar, member, jars)
            jars[path] = path
            classes[path] = [n[:-6].replace("/", ".") for n in jar.namelist()
                             if n.endswith(".class") and not n.startswith("META-INF/") and n != "module-info.class"]
if refusals:
    sys.exit("\n".join(refusals))
for rule in rules:
    scope_filters(rule)
    rule["scope"] = list(rule["scope"])
render(input_file.parent, dict(classes=classes, rules=rules), classes)
