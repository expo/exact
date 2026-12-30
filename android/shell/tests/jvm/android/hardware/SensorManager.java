package android.hardware;

public final class SensorManager {
    public SensorEventListener listener;
    public int registrations;
    public boolean missing;

    public Sensor getDefaultSensor(int type) {
        if (type != Sensor.TYPE_ACCELEROMETER) throw new AssertionError("sensor " + type);
        return missing ? null : new Sensor();
    }

    public boolean registerListener(SensorEventListener value, Sensor sensor, int periodUs) {
        if (listener != null) throw new AssertionError("duplicate registration");
        // A faster rate needs a permission.
        if (periodUs < 5_000) throw new AssertionError("period " + periodUs);
        listener = value;
        registrations++;
        return true;
    }

    public void unregisterListener(SensorEventListener value) {
        if (listener != value) throw new AssertionError("wrong listener");
        listener = null;
    }
}
