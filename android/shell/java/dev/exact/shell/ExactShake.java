package dev.exact.shell;

import android.app.Activity;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;

/**
 * Tells a game that the phone was shaken. It reads the accelerometer only while the world's
 * bindings name `Shake` and the Activity is resumed with its window focused. Every call is on
 * the main thread, where the sensor's samples also arrive.
 */
final class ExactShake implements SensorEventListener {
    // Up to 200 Hz needs no permission. 25 Hz still puts several samples in each swing.
    private static final int PERIOD_US = 40_000;

    private final Activity activity;
    private final Runnable shaken;
    private boolean wanted;
    private boolean resumed;
    private boolean focused;
    private boolean closed;
    private SensorManager sensors;
    /** Present while the sensor is read. */
    private Recognizer reading;

    ExactShake(Activity activity, Runnable shaken) {
        this.activity = activity;
        this.shaken = shaken;
    }

    void want(boolean value) {
        wanted = value;
        update();
    }

    void resumed(boolean value) {
        resumed = value;
        update();
    }

    void focused(boolean value) {
        focused = value;
        update();
    }

    /** Stops for good. A world's later answer starts nothing. */
    void close() {
        closed = true;
        update();
    }

    static Sensor accelerometer(SensorManager manager) {
        return manager == null ? null : manager.getDefaultSensor(Sensor.TYPE_ACCELEROMETER);
    }

    private void update() {
        boolean read = wanted && resumed && focused && !closed;
        if (read == (reading != null)) return;
        if (!read) {
            reading = null;
            sensors.unregisterListener(this);
            return;
        }
        sensors = activity.getSystemService(SensorManager.class);
        Sensor accelerometer = accelerometer(sensors);
        if (accelerometer != null && sensors.registerListener(this, accelerometer, PERIOD_US)) {
            reading = new Recognizer();
        }
    }

    @Override public void onSensorChanged(SensorEvent event) {
        // A sample can already be queued when the listener is removed.
        if (reading == null) return;
        float[] at = event.values;
        if (reading.sample(at[0], at[1], at[2], event.timestamp / 1e6)) shaken.run();
    }

    @Override public void onAccuracyChanged(Sensor sensor, int accuracy) {}

    /** The rule of `recognizer` in `game/web/shake.mjs`, which explains it. */
    static final class Recognizer {
        private static final double SWING = 12;
        private static final double GAP = 500;
        private static final double SPAN = 150;
        private static final double SMOOTH = 250;

        private final double[] gravity = new double[3];
        private final double[] swing = new double[3];
        private double last = Double.NaN;
        private double first;
        private double at = Double.NEGATIVE_INFINITY;
        private int swings;
        private boolean done;

        /** Takes an acceleration with gravity (m/s²) and its time (ms). */
        boolean sample(double x, double y, double z, double now) {
            if (!Double.isFinite(x + y + z + now)) return false;
            double[] sample = {x, y, z};
            double step = now - last;
            last = now;
            if (!(step >= 0 && step <= GAP)) {
                System.arraycopy(sample, 0, gravity, 0, 3);
                at = Double.NEGATIVE_INFINITY;
                swings = 0;
                done = false;
                return false;
            }
            double[] moved = new double[3];
            double size = 0;
            double along = 0;
            for (int i = 0; i < 3; i++) {
                gravity[i] += (sample[i] - gravity[i]) * step / (SMOOTH + step);
                moved[i] = sample[i] - gravity[i];
                size += moved[i] * moved[i];
                along += moved[i] * swing[i];
            }
            if (now - at > GAP) {
                swings = 0;
                done = false;
            }
            if (Math.sqrt(size) < SWING) return false;
            if (swings == 0) first = now;
            if (swings == 0 || along < 0) {
                swings++;
                System.arraycopy(moved, 0, swing, 0, 3);
            }
            at = now;
            if (done || swings < 3 || now - first < SPAN) return false;
            done = true;
            return true;
        }
    }
}
