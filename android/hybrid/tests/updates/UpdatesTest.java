package exact.android;

import android.app.ApplicationExitInfo;
import android.content.res.AssetManager;
import java.io.FileNotFoundException;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.CompletableFuture;

/** The parts of the update client that decide without the system. */
public final class UpdatesTest {
    public static void main(String[] args) throws Exception {
        filesOfOneRelease();
        endsOfALaunch();
        System.out.println("UpdatesTest passed");
    }

    private static ReleaseFiles release(Map<String, byte[]> update) {
        ReleaseFiles files = new ReleaseFiles(new AssetManager());
        files.setUpdate(CompletableFuture.completedFuture(update));
        return files;
    }

    private static String read(ReleaseFiles files, String name) throws Exception {
        return new String(files.open(name).readAllBytes());
    }

    private static void filesOfOneRelease() throws Exception {
        check(read(release(null), "app.ibc").equals("APK app.ibc"), "the embedded release");
        Map<String, byte[]> update = new HashMap<>();
        update.put("app.plan", "new plan".getBytes());
        update.put("app.ibc", null);
        check(read(release(update), "app.plan").equals("new plan"), "the update's plan");
        String paired = null;
        try {
            paired = read(release(update), "app.ibc");
        } catch (FileNotFoundException expected) {
        }
        check(paired == null, "an update never runs with a file of the APK: " + paired);
    }

    private static void endsOfALaunch() {
        int[] crashes = {
            ApplicationExitInfo.REASON_CRASH,
            ApplicationExitInfo.REASON_CRASH_NATIVE,
            ApplicationExitInfo.REASON_ANR,
            ApplicationExitInfo.REASON_INITIALIZATION_FAILURE,
        };
        for (int reason : crashes) end(reason, 0, 7, 2_000);
        int[] stops = {
            ApplicationExitInfo.REASON_LOW_MEMORY,
            ApplicationExitInfo.REASON_USER_REQUESTED,
            ApplicationExitInfo.REASON_USER_STOPPED,
            ApplicationExitInfo.REASON_PERMISSION_CHANGE,
            ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE,
            ApplicationExitInfo.REASON_DEPENDENCY_DIED,
            ApplicationExitInfo.REASON_OTHER,
            ApplicationExitInfo.REASON_FREEZER,
            ApplicationExitInfo.REASON_PACKAGE_STATE_CHANGE,
            ApplicationExitInfo.REASON_PACKAGE_UPDATED,
        };
        for (int reason : stops) end(reason, 0, 7, -1);
        end(ApplicationExitInfo.REASON_SIGNALED, 9, 7, -1);
        end(ApplicationExitInfo.REASON_SIGNALED, 11, 7, 2_000);
        // Unknown ends keep the rule for a launch without a report.
        end(ApplicationExitInfo.REASON_EXIT_SELF, 1, 0, -1);
        end(ApplicationExitInfo.REASON_UNKNOWN, 0, 0, -1);
        check(PriorExit.Companion.of(7, -5, ApplicationExitInfo.REASON_CRASH, 0).getCrashed() == 0,
            "a clock that moved back leaves a crash a crash");
    }

    private static void end(int reason, int status, long boot, long crashed) {
        PriorExit prior = PriorExit.Companion.of(7, 2_000, reason, status);
        check(prior.getBoot() == boot && prior.getCrashed() == crashed,
            "reason " + reason + ": boot " + prior.getBoot() + ", crashed " + prior.getCrashed());
    }

    private static void check(boolean holds, String what) {
        if (!holds) throw new AssertionError(what);
    }
}
