# What will Enter run?

Open More with Arrow Down. Save has focus. Press Page Down once, then Enter.

Before the change, Page Down scrolls past Save. Enter still runs Save. With the change, Print has focus and an outline. Enter runs Print. Edit and Delete, at either end, are disabled.

![The focused row and the command the page ran](the-key-and-its-command.png)

[Each press and its result](presses.csv) · [Before the fix](before-focus.png) · [After the fix](after-focus.png) · [Save ran](before-result.png) · [Print ran](after-result.png)

The two images above the Enter results show the menu just after Page Down. Clicking Quote at its newly visible center runs Quote on both versions.

## Repeat it

Use the SDK’s Rust toolchain, Python with Playwright, and Chromium at `/usr/bin/chromium`. Run this in the folder with this README.

```sh
python3 replay.py /path/to/sdk-before /tmp/menu-before release
python3 replay.py /path/to/sdk-after /tmp/menu-after release
```

Use fresh output folders. Change `release` to `dev` to run the Dev publisher. The browser reads files from a local Python server. In each output folder, `visits/what-happened.json` records each key, the focused row, which rows receive a click at their center, and the command the page ran. The PNGs beside it are the full browser viewport.

[Versions used for these images](versions.txt)
