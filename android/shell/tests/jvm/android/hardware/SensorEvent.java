package android.hardware;

public final class SensorEvent {
    public final float[] values;
    public long timestamp;

    public SensorEvent(float x, float y, float z, long timestamp) {
        values = new float[] {x, y, z};
        this.timestamp = timestamp;
    }
}
