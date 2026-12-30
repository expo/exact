# Paste a picture from another app

Install the [Paste picture app](../paste-picture) and build this directory's
manifest and `Copy.java` as a separate Android app. Open Paste picture.
With the emulator selected, run the following command for each `kind`,
then press **Paste a picture** when the window returns.

```sh
adb shell am start -W -n test.clip/.Copy --es kind png
```

| kind | Expected result |
| --- | --- |
| png | Red, 16 by 8 |
| jpeg | Green, 16 by 8 |
| text | 0 by 0 |
| denied | PermissionDenied |
| fake | INVALID_IMAGE |
| huge | PAYLOAD_TOO_LARGE for 64 MiB plus one byte |
| pixels | PAYLOAD_TOO_LARGE for 9,000 by 9,000 pixels |
| slow | UNAVAILABLE before the provider returns at four seconds |

After the slow read ends, the picture must stay absent. Close the session
and check that its two PNGs are gone from `cache/tmp/picked`.
