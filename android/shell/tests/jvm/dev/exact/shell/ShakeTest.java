package dev.exact.shell;

import android.app.Activity;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Bundle;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

public final class ShakeTest {
    private static final List<double[]> shake = new ArrayList<>();
    /** The sample of `shake` that completes it. */
    private static int completes;

    private static native String calls();
    private static native void wantShake(Object host, boolean wanted);
    private static native void reportReady(Object host);

    public static void main(String[] args) throws Exception {
        recognizesTheTraces(Files.readAllLines(Path.of(args[1])));
        if (args[0].equals("activity")) activity();
        else world();
    }

    private static void recognizesTheTraces(List<String> lines) {
        String name = null;
        int expected = 0;
        int found = 0;
        int traces = 0;
        ExactShake.Recognizer recognizer = null;
        for (String line : lines) {
            if (line.startsWith("#") || line.isBlank()) continue;
            String[] words = line.split(" ");
            if (words[0].equals("=")) {
                check(found == expected, name + " held " + found + " shakes, not " + expected);
                name = words[1];
                expected = Integer.parseInt(words[2]);
                found = 0;
                traces++;
                recognizer = new ExactShake.Recognizer();
                continue;
            }
            double[] sample = new double[4];
            for (int i = 0; i < 4; i++) sample[i] = Double.parseDouble(words[i]);
            if (recognizer.sample(sample[1], sample[2], sample[3], sample[0])) {
                found++;
                if (name.equals("shake")) completes = shake.size();
            }
            if (name.equals("shake")) shake.add(sample);
        }
        check(found == expected, name + " held " + found + " shakes, not " + expected);
        check(traces > 1 && !shake.isEmpty(), "read no traces");
    }

    private static void activity() {
        ExactSurfaceActivity activity = new ExactSurfaceActivity();
        SensorManager sensors = activity.getSystemService(SensorManager.class);
        activity.getIntent().putExtra("game", "accepted");
        activity.onCreate(new Bundle());
        activity.onResume();
        activity.onWindowFocusChanged(true);
        reportReady(activity);
        activity.runMainCallbacks();
        check(sensors.registrations == 0, "read the sensor for a game with no shake");

        wantShake(activity, true);
        check(sensors.listener == null, "registered off the main executor");
        activity.runMainCallbacks();
        check(sensors.listener != null, "did not read the sensor for a binding");
        play(sensors.listener, 0, shake.size());
        check(shakes(1) == 1, "one shake sent " + shakes(1));

        // Focus is lost one sample before a shake is complete.
        play(sensors.listener, 0, completes);
        SensorEventListener late = sensors.listener;
        activity.onWindowFocusChanged(false);
        check(sensors.listener == null, "read the sensor without focus");
        play(late, 0, shake.size());
        check(shakes(1) == 1, "a late sample reached native");
        activity.onWindowFocusChanged(true);
        check(sensors.listener != null, "did not resume after focus returned");
        play(sensors.listener, completes, completes + 1);
        check(shakes(1) == 1, "a shake from before the return was sent");

        activity.onPause();
        check(sensors.listener == null, "read the sensor while paused");
        activity.onResume();
        wantShake(activity, false);
        activity.runMainCallbacks();
        check(sensors.listener == null, "read the sensor after the binding went");
        wantShake(activity, true);
        activity.runMainCallbacks();
        play(sensors.listener, 0, shake.size());
        check(shakes(1) == 2, "the second shake was lost");

        activity.onDestroy();
        check(sensors.listener == null, "leaked the listener");
        wantShake(activity, true);
        activity.runMainCallbacks();
        check(sensors.listener == null, "a late answer started the sensor");
    }

    private static void world() {
        Activity activity = new Activity();
        SensorManager sensors = activity.getSystemService(SensorManager.class);
        ExactWorldSurface world = new ExactWorldSurface(activity, "game", new ExactWorldSurface.Listener() {
            public void onReady() {}
            public void onFailure(String message) {}
            public void onRecord(String json) {}
        });
        check(world.accelerometerAvailable() == null, "answered before ready");
        reportReady(world);
        activity.runMainCallbacks();
        check(Boolean.TRUE.equals(world.accelerometerAvailable()), "missed the sensor");
        world.onResume();
        world.onWindowFocusChanged(true);
        activity.runMainCallbacks();
        check(sensors.registrations == 0, "read the sensor for a world with no shake");
        sensors.missing = true;
        check(Boolean.FALSE.equals(world.accelerometerAvailable()), "invented a sensor");
        wantShake(world, true);
        activity.runMainCallbacks();
        check(sensors.registrations == 0, "read a missing sensor");
        sensors.missing = false;
        activity.sensors = null;
        world.onPause();
        world.onResume();
        check(sensors.registrations == 0, "read a sensor with no service");
        activity.sensors = sensors;
        world.onPause();
        world.onResume();
        play(sensors.listener, 0, shake.size());
        check(shakes(42) == 1, "one shake sent " + shakes(42));
        world.onWindowFocusChanged(false);
        check(sensors.listener == null, "read the sensor without focus");
        world.onWindowFocusChanged(true);
        SensorEventListener late = sensors.listener;
        world.onDestroy();
        check(world.accelerometerAvailable() == null, "answered after close");
        check(sensors.listener == null, "leaked the listener");
        play(late, 0, shake.size());
        check(shakes(42) == 1, "a destroyed world was shaken");
    }

    private static void play(SensorEventListener listener, int from, int to) {
        for (double[] at : shake.subList(from, to)) {
            listener.onSensorChanged(new SensorEvent(
                    (float) at[1], (float) at[2], (float) at[3], (long) (at[0] * 1e6)));
        }
    }

    private static int shakes(long handle) {
        return calls().split("shake:" + handle + ";", -1).length - 1;
    }

    private static void check(boolean condition, String reason) {
        if (!condition) throw new AssertionError(reason);
    }
}
