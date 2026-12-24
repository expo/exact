package android.util;

import java.util.LinkedHashMap;

public class LruCache<K, V> {
    private final LinkedHashMap<K, V> entries = new LinkedHashMap<>(16, 0.75f, true);
    private int maxSize;

    public LruCache(int maxSize) { this.maxSize = maxSize; }
    public synchronized int maxSize() { return maxSize; }
    public synchronized void resize(int limit) {
        maxSize = limit;
        trimToSize(limit);
    }

    protected int sizeOf(K key, V value) { return 1; }
    protected void entryRemoved(boolean evicted, K key, V oldValue, V newValue) {}

    public synchronized int size() {
        return entries.entrySet().stream().mapToInt(e -> sizeOf(e.getKey(), e.getValue())).sum();
    }

    public synchronized V get(K key) { return entries.get(key); }
    public synchronized V remove(K key) { return entries.remove(key); }
    public synchronized V put(K key, V value) {
        V prior = entries.put(key, value);
        trimToSize(maxSize);
        return prior;
    }

    public synchronized void trimToSize(int limit) {
        while (size() > limit) {
            K key = entries.keySet().iterator().next();
            entryRemoved(true, key, entries.remove(key), null);
        }
    }

    public void evictAll() { trimToSize(0); }
}
