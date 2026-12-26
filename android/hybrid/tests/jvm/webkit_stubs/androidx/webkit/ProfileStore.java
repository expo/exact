package androidx.webkit;

import java.util.TreeSet;

public class ProfileStore {
    public static final TreeSet<String> names = new TreeSet<>();
    public static ProfileStore getInstance() { return new ProfileStore(); }
    public Profile getOrCreateProfile(String name) {
        names.add(name);
        return () -> name;
    }
}
