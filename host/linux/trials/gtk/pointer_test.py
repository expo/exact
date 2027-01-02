"""Turn an app's own game with a held pointer, on X11 and on Wayland (LLP 1009 D16).

    pointer_test.py exact

`exact` is the CLI beside a presenter that has the `surfaces` feature. The game is the one of the tests in
`game/surface/linux`. On the X server of DISPLAY, which needs no window manager, `xdotool` moves the mouse. Then
Weston 13 runs without a screen and with the module `weston_input.c`, which this test compiles.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CONTRACT = """
component App:
  view:
    canvas surface=look() width="100%" height=300 aria-label="Look"
"""
APP = {"app": {"id": "org.exact3.look", "name": "Look"}, "host": {"linux": {}}, "worlds": {"look": "look-game"}}
ENGINE = ["2d", "core", "hosted", "input", "render-core", "session"]
MANIFEST = f"""[workspace]
[package]
name = "look-game"
version = "0.1.0"
edition = "2021"
[package.metadata.exact.world]
renderer = "baked"
[dependencies]
{"".join(f'exact-game-{name} = {{ path = "{ROOT}/game/{name}" }}{chr(10)}' for name in ENGINE)}
exact-gpu-device = {{ path = "{ROOT}/gpu/device" }}
[dev-dependencies]
exact-game-bake = {{ path = "{ROOT}/game/bake" }}
"""
BAKE = """use exact_game_bake::*;
use exact_game_hosted::exact_game_host::ViewFacts;

fn main() -> Result<(), String> {
    let spec = BakeSpec {
        name: "look-game",
        renderer: RendererKind::Standard,
        producers: look_game::producers,
        make_world: |caps, eager| look_game::world(None, caps, eager),
        view: ViewFacts { points: [320.0, 180.0], scale: 1.0, safe: [0.0; 4] },
        frames: 8,
        period_ns: 16_666_667,
        probes: &[],
        compute_shaders: None,
        render_shaders: None,
    };
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["--verify", target, file] => {
            let bundle = std::fs::read(file).map_err(|e| e.to_string())?;
            verify_bundle(&spec, &bundle, TargetKind::parse(target)?).map(drop)
        }
        ["--contract", target, file, "--meta", meta] => {
            let report = bake_spec(&spec, TargetKind::parse(target)?)?;
            write_meta(meta.as_ref(), &report)?;
            write_bundle(file.as_ref(), &report)
        }
        _ => Err("unknown arguments".into()),
    }
}
"""
WIDTH = 480
CLICK = [100, 120]
LEFT = 0x110
# The code of each key in `linux/input-event-codes.h`.
KEYS = {"Escape": 1, "m": 50}


def built(cli, folder):
    """Builds the app in `folder` and answers its program."""
    for part in ("src", "examples"):
        (folder / part).mkdir()
    (folder / "app.contract").write_text(CONTRACT)
    (folder / "app.json").write_text(json.dumps(APP))
    (folder / "Cargo.toml").write_text(MANIFEST)
    (folder / "examples/bake_shaders.rs").write_text(BAKE)
    shutil.copy(ROOT / "game/surface/linux/tests/look/mod.rs", folder / "src/lib.rs")
    # The versions that the engine's own games have. Cargo adds this crate to them.
    shutil.copy(ROOT / "game/Cargo.lock", folder)
    subprocess.run(["cargo", "metadata", "--format-version=1"], cwd=folder, check=True,
                   stdout=subprocess.DEVNULL)
    report = subprocess.run([cli, "build", "linux", "--json"], cwd=folder, text=True, stdout=subprocess.PIPE)
    answer = json.loads(report.stdout)
    assert report.returncode == 0, answer
    return answer["result"]["product_path"]


def until(what, read, timeout=20):
    end = time.monotonic() + timeout
    while not (value := read()):
        assert time.monotonic() < end, f"no {what}"
        time.sleep(0.02)
    return value


class Look:
    """The app in a window, and what its game writes to standard error."""

    def __init__(self, program, folder, env):
        self.log = Path(tempfile.mkstemp(dir=folder, suffix=".txt")[1])
        data = tempfile.mkdtemp(dir=folder)
        with self.log.open("w") as log:
            self.app = subprocess.Popen([program], stderr=log, env=dict(os.environ, XDG_DATA_HOME=data, **env))

    def __enter__(self):
        return self

    def __exit__(self, kind, *_):
        self.app.kill()
        self.app.wait()
        if kind:
            print(self.log.read_text()[-3000:], file=sys.stderr)

    def seen(self):
        """Where the game looks, or none before its first picture."""
        assert self.app.poll() is None, self.log.read_text()
        told = [line for line in self.log.read_text().splitlines() if line.startswith("turned ")]
        return json.loads(told[-1].removeprefix("turned ")) if told else None

    def until(self, what, is_so):
        try:
            return until(what, lambda: (seen := self.seen()) and is_so(seen) and seen)
        except AssertionError as error:
            raise AssertionError(f"{error}: {self.seen()}") from None


class X11:
    """The mouse and the keys of an X server."""
    env = {"GDK_BACKEND": "x11"}

    def __init__(self):
        # The mouse goes as far as the test says.
        self.run("xset", "m", "1/1", "0")

    def run(self, *args):
        return subprocess.run([str(arg) for arg in args], check=True, text=True,
                              stdout=subprocess.PIPE).stdout

    def front(self, look):
        """Gives the newest window of the app the keyboard, and answers a place on its canvas."""
        window = self.run("xdotool", "search", "--sync", "--onlyvisible", "--pid", look.app.pid).split()[-1]
        self.run("xdotool", "windowsize", "--sync", window, WIDTH, 360)
        until("focus", lambda: self.run("xdotool", "windowfocus", window, "getwindowfocus", "-f").strip() == window)

    def put(self, x, y):
        self.run("xdotool", "mousemove", x, y)

    def place(self):
        words = self.run("xdotool", "getmouselocation").split()
        return [int(word.split(":")[1]) for word in words[:2]]

    def move(self, x, y):
        self.run("xdotool", "mousemove_relative", "--", x, y)

    def wait_held(self, _look):
        """The window puts a held pointer in the middle of the canvas."""
        until("held pointer", lambda: self.place() != CLICK)

    def button(self, down):
        self.run("xdotool", "mousedown" if down else "mouseup", 1)

    def key(self, name):
        self.run("xdotool", "key", name)


class Wayland:
    """The mouse and the keys of Weston, by the lines that `weston_input.c` reads."""

    def __init__(self, folder):
        self.folder = folder
        flags = ["pkg-config", "--cflags", "libweston-13", "pixman-1", "wayland-server", "xkbcommon"]
        flags = subprocess.run(flags, check=True, text=True, stdout=subprocess.PIPE).stdout.split()
        module = folder / "input.so"
        source = Path(__file__).with_name("weston_input.c")
        subprocess.run(["cc", "-shared", "-fPIC", "-Wall", "-Werror", "-o", module, source, *flags], check=True)
        pipe = folder / "input"
        os.mkfifo(pipe)
        run = folder / "run"
        run.mkdir(mode=0o700)
        self.env = {"GDK_BACKEND": "wayland", "XDG_RUNTIME_DIR": str(run), "WAYLAND_DISPLAY": "exact-test"}
        self.server = subprocess.Popen(
            ["weston", "--backend=headless", "--renderer=pixman", "--shell=kiosk", "--no-config", "--idle-time=0",
             f"--width={WIDTH}", "--height=360", "--socket=exact-test", f"--modules={module}",
             f"--log={folder}/weston.log"],
            env=dict(os.environ, XDG_RUNTIME_DIR=str(run), EXACT_INPUT=str(pipe)))
        try:
            until("Weston", (run / "exact-test").exists)
        except AssertionError:
            self.close()
            raise
        self.pipe = pipe.open("w", buffering=1)

    def close(self):
        self.server.terminate()
        self.server.wait()

    def front(self, _look):
        """The shell gives the newest window the whole screen and the keyboard."""

    def put(self, x, y):
        self.move(-9999, -9999)
        self.move(x, y)

    def move(self, x, y):
        self.pipe.write(f"move {x} {y}\n")

    def wait_held(self, look):
        """The pointer turns the game once Weston has answered the window."""
        before = look.seen()["x"]

        def turned():
            self.move(1, 0)
            return look.seen()["x"] != before

        until("held pointer", turned)
        # The moves that came before the answer and after this turn are there by now too.
        last = None
        while last != (last := look.seen()):
            time.sleep(0.2)

    def button(self, down):
        self.pipe.write(f"button {LEFT} {int(down)}\n")

    def key(self, name):
        self.pipe.write(f"key {KEYS[name]} 1\nkey {KEYS[name]} 0\n")


def turns(server, program, folder):
    """A click takes the pointer, which then turns the game further than the window is wide."""
    with Look(program, folder, server.env) as look:
        look.until("first picture", lambda seen: True)
        server.front(look)
        x = y = shots = 0

        def move(right, down, times=1):
            nonlocal x, y
            for _ in range(times):
                server.move(right, down)
                x, y = x + right, y - down
                # On X11 a window that is late lets the pointer reach the edge of the screen.
                look.until(f"turn to {x} {y}", lambda seen: (seen["x"], seen["y"]) == (x, y))

        def click():
            nonlocal shots
            shots += 1
            for down in (True, False):
                server.button(down)
            look.until(f"shot {shots}", lambda seen: seen["shots"] == shots)

        def take():
            nonlocal x
            server.put(*CLICK)
            click()
            server.wait_held(look)
            x = look.seen()["x"]

        # Before a click the pointer is the person's.
        server.put(*CLICK)
        server.move(50, 0)
        time.sleep(0.3)
        assert look.seen()["x"] == 0, look.seen()

        take()
        move(90, 0, 50)
        move(-70, 40, 80)
        move(0, -60, 90)
        # A held pointer also clicks.
        click()
        assert look.seen()["x"] == x, look.seen()

        def released(why):
            if isinstance(server, X11):
                until(f"pointer back after {why}", lambda: server.place() == CLICK)
            before = look.seen()
            for _ in range(5):
                server.move(8, 3)
            time.sleep(0.3)
            assert look.seen() == before, f"{why}: the game still turns"
            if isinstance(server, X11):
                assert server.place() == [CLICK[0] + 40, CLICK[1] + 15], f"{why}: {server.place()}"

        server.key("Escape")
        released("Escape")
        take()
        move(90, 0, 20)

        # The menu of the game needs the pointer.
        server.key("m")
        look.until("menu", lambda seen: seen["menu"])
        released("the menu")
        server.key("m")
        look.until("game after the menu", lambda seen: not seen["menu"])
        server.put(*CLICK)
        released("the return from the menu")
        take()
        move(90, 0, 20)

        with Look(program, folder, server.env) as other:
            other.until("other window", lambda seen: True)
            server.front(other)
            released("another window")
        server.front(look)
        server.put(*CLICK)
        released("the other window")
        take()
        move(-90, 0, 20)


def main(cli):
    with tempfile.TemporaryDirectory() as app, tempfile.TemporaryDirectory() as folder:
        program, folder = built(cli, Path(app)), Path(folder)
        turns(X11(), program, folder)
        print("X11 passed", flush=True)
        wayland = Wayland(folder)
        try:
            turns(wayland, program, folder)
        except BaseException:
            print((folder / "weston.log").read_text()[-3000:], file=sys.stderr)
            raise
        finally:
            wayland.close()
        print("Wayland passed")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: pointer_test.py exact")
    main(str(Path(sys.argv[1]).resolve()))
