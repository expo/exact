from pathlib import Path
import json,shutil,subprocess,sys,tempfile

here=Path(__file__).resolve().parent
checkout,destination,mode=sys.argv[1:]
sdk=Path(checkout).resolve(strict=True)
assert mode in ("release","dev")
folder=Path(destination).resolve()
folder.mkdir()
with tempfile.TemporaryDirectory(dir=folder) as temp:
    root=Path(temp)
    shutil.copyfile(here/"publisher.lock",root/"Cargo.lock")
    (root/"src").mkdir()
    shutil.copyfile(here/"publisher.rs",root/"src/main.rs")
    manifest='[package]\nname="publish-one-public-exact-fixture"\nversion="0.1.0"\nedition="2024"\n\n'
    manifest+='[workspace]\n\n[dependencies]\nexact-static-web={path='+json.dumps(str(sdk/"web"))+'}\n'
    (root/"Cargo.toml").write_text(manifest)
    subprocess.run(["cargo","run","--locked","--",here/"app",folder/"site",mode],cwd=root,check=True)
subprocess.run([sys.executable,here/"record.py",folder/"site",folder/"visits"],check=True)
