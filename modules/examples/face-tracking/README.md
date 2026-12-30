# Drive an Android avatar from camera frames

Use this example when a Kotlin module already owns a front camera. The app
handles permission, capture, orientation and lifecycle. Inference runs on
the device. The renderer receives one record for each tracked image on the
calling thread. No Contract update is needed.

## Package the tracker

Copy [AvatarVideo.kt](AvatarVideo.kt), [AvatarFrames.kt](AvatarFrames.kt)
and [SDK](SDK) into the Android directory of your module. The example uses
`package exact.local.avatar`. Change it to match your module. If you already
have a Gradle project, merge the dependency, include the
[R8 rules](SDK/src/main/resources/META-INF/proguard/face.pro) in its JAR
under `META-INF/proguard/` and [regenerate its pins](../../AUTHORING.md#lock-a-gradle-library).
Warm the cache from the SDK directory with
`gradle assemble dependencies --configuration runtimeClasspath`.

Download the [Face Landmarker float16 model, version 1](https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task)
as `assets/face.task`. Check its SHA-256 before packaging it.

```text
64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff
```

Merge [AndroidManifest.xml](AndroidManifest.xml) into the app’s
`android/AndroidManifest.xml`. Its rules remove network permissions and
background components contributed by the transport libraries. Review the
rules if another feature uses those libraries.

Merge these entries into `app.json` to bundle the model and approve the
arm64 library.

```json
{
  "host": {"android": {"assets": ["assets/face.task"]}},
  "android": {
    "contributions": {
      "com.google.mediapipe:tasks-vision:0.10.29": [
        "jni/arm64-v8a/libmediapipe_tasks_vision_jni.so"
      ]
    }
  }
}
```

The model takes 3,758,596 bytes and the arm64 native library takes
10,422,848 bytes before compression, plus the JVM classes and dependencies.
Only the app that copies the example needs these inputs. MediaPipe publishes
its [source](https://github.com/google-ai-edge/mediapipe/blob/master/LICENSE)
and [models](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker#models)
under Apache 2.0 unless marked otherwise. Include the license and applicable
notices when distributing the app. Review the
[SDK privacy notice](https://ai.google.dev/edge/mediapipe/solutions/privacy)
and explain camera use in your app.

## Feed the renderer

Create one tracker per capture on a worker thread. Keep the same worker for
every call. Here `renderer.update` copies the values into the game input queue.

```kotlin
val video = AvatarVideo(context) { seconds, values ->
    if (values == null) renderer.reset() else renderer.update(seconds, values)
}
try {
    for (frame in cameraFrames) {
        video.accept(frame.bitmap, frame.timestampNs / 1_000_000L)
    }
} finally {
    video.close()
}
```

Pass upright, unmirrored ARGB_8888 bitmaps with increasing millisecond
timestamps. The adapter skips repeated and older timestamps before inference.
Each call consumes and recycles the bitmap. Keep at most the
latest waiting frame if inference falls behind. End the loop on pause or
stop. The callback receives null once on face loss or when closing with a
tracked face. Copy the 64 floats before returning if another thread needs
them. The array is reused.

Slots 0–51 follow the [Swift order](../../schema/src/local/install/face-tracking/Provider.swift).
For example, read left blink at 8 and jaw opening at 24. The model supplies
51 matching weights. The adapter ignores `_neutral` and leaves `tongueOut`
at zero. Slots 52–55 are the camera-relative head quaternion in x, y, z, w
order. Hold the camera steady when comparing with world-space motion.
The model supplies no eye transforms, so slots 56–63 hold two identities.

## Check the mapping

From the repository root, set `core` and `vision` to the paths of
`classes.jar` extracted separately from the locked tasks-core and
tasks-vision AARs. Run the JVM test against the Swift provider.

```sh
p=modules/examples/face-tracking
kotlinc -cp "$core:$vision" "$p"/AvatarFrames*.kt -d "$TMPDIR/avatar.jar"
kotlin -cp "$core:$vision:$TMPDIR/avatar.jar" exact.local.avatar.AvatarFramesTestKt \
  modules/schema/src/local/install/face-tracking/Provider.swift
```
