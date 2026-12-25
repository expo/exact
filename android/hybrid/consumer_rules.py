"""Write consumer.pro: the shrinker rules of each library, limited to the classes in its scope."""
# Exclude other program classes before the original R8 name filter. Collapse
# whole packages only when no class in scope belongs to that package.
import json, re, sys, zipfile
from pathlib import Path
src = Path(sys.argv[1])
graph = json.loads((src / "ExactLibraries.json").read_bytes())
classes = graph["classes"]
program = set().union(*classes.values())
for path in sys.argv[2:] + list(src.glob("resources.jar")):
    with zipfile.ZipFile(path) as jar:
        program.update(n[:-6].replace("/", ".") for n in jar.namelist()
                       if n.endswith(".class") and not n.startswith("META-INF/"))

def exclude(allowed):
    prefixes = {name[:i] for name in allowed for i, c in enumerate(name) if c == "."}
    filters = set()
    for name in program - allowed:
        for i, c in enumerate(name):
            if c == "." and name[:i] not in prefixes:
                name = name[:i] + ".**"
                break
        if not re.fullmatch(r"[\w$-]+(?:\.[\w$-]+)*(?:\.\*\*)?", name):
            sys.exit("Invalid Android class name. Supply JARs with Java binary names.")
        filters.add("!" + name + ",")
    return "".join(sorted(filters))

with (src / "consumer.pro").open("x") as out:
    for group in graph["rules"]:
        allowed = set().union(*(classes[key] for key in group["scope"]))
        blocked = exclude(allowed)

        def scoped(spec):
            # R8 can resolve a literal before testing a negated literal in the same list.
            names = re.split(r"\s+extends\s|\s+implements\s|\s*\{", spec, maxsplit=1)[0]
            original = [n.strip() for n in names.split(",")]
            selected = [n for n in original if n not in program or n in allowed]
            if selected == original or any(not n.startswith("!") for n in selected):
                return blocked + ",".join(selected) + spec[len(names):]

        def shifted(text):
            # R8 numbers the wildcards of an annotation first, then those of the excluded names.
            return re.sub(r"<(\d+)>", lambda n: f"<{int(n[1]) + (int(n[1]) > first and blocked.count('.**'))}>", text)

        for head, spec, condition in group["directives"]:
            if condition:
                kind, when = condition
                first = len(re.findall(r"\*+|\?", kind))
                when = scoped(shifted(when))
                if not when:
                    continue
                head, spec = kind + when + "\n" + shifted(head), shifted(spec)
            if spec:
                spec = scoped(spec)
                if not spec:
                    continue
            print(head + spec, file=out)
    print("-keep class exact.android.app." + (src / "consumer-marker").read_text(), file=out)
