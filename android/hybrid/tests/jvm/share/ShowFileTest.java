package exact.android;

import android.content.Intent;
import android.database.MatrixCursor;
import android.net.Uri;
import exact.modules.exact_share.ShownFiles;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.RandomAccessFile;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

public final class ShowFileTest {
    private final ExactActivity app = new ExactActivity();
    private final ShownFiles provider = new ShownFiles();
    private final Path papers;
    private final File copies;

    private ShowFileTest(String storage) throws Exception {
        app.storage = new File(storage);
        app.files = provider;
        provider.context = app;
        papers = app.getFilesDir().toPath().resolve("data/papers");
        copies = new File(app.getCacheDir(), "exact-show");
        Files.createDirectories(papers);
    }

    /** What the app launched for one call, or null when it refused. */
    private Intent show(String path, String title) throws Exception {
        int before = app.launches.size();
        ShowFileKt.showFile(app, "\u0001" + path + "\0" + title, () -> true);
        app.runNext();
        assert !app.getPreparing$main();
        return app.launches.size() == before ? null : app.launches.get(before);
    }

    private int copied() {
        String[] names = copies.list();
        return names == null ? 0 : names.length;
    }

    private void closed(String address) throws Exception {
        try {
            provider.openFile(Uri.parse(address), "r");
        } catch (Exception refused) {
            // Kotlin declares no checked exception, so javac refuses a catch of this one.
            if (refused instanceof FileNotFoundException) return;
            throw refused;
        }
        throw new AssertionError("opened " + address);
    }

    public static void main(String[] args) throws Exception {
        var test = new ShowFileTest(args[0]);
        test.showsACopy();
        test.refuses();
        test.keepsTheOrder();
        test.names();
    }

    private void showsACopy() throws Exception {
        Path plan = Files.writeString(papers.resolve("floor plan.pdf"), "first");
        Intent view = show("app:/data/papers/floor plan.pdf", "");
        assert view.action.equals("android.intent.action.VIEW") && !view.chooser;
        assert view.type.equals("application/pdf");
        assert view.flags == 1 : "only a grant to read, not " + view.flags;
        assert view.data.getAuthority().equals("dev.exact.test.exact-show");
        var row = (MatrixCursor) provider.query(view.data, null, null, null, null);
        assert row.values.equals(List.of("floor plan.pdf", 5L)) : row.values;

        File copy = provider.openFile(view.data, "r").file();
        Files.writeString(plan, "second");
        assert Files.readString(copy.toPath()).equals("first");
        Files.writeString(copy.toPath(), "marked");
        assert Files.readString(plan).equals("second");
        try {
            provider.openFile(view.data, "rw");
            throw new AssertionError("a viewer can write");
        } catch (SecurityException expected) {
        }
        String address = view.data.toString();
        closed(address.replace(".exact-show/", ".exact-share/"));
        closed(address.replace("floor%20plan.pdf", ".."));
        closed(address.replace("floor%20plan.pdf", "..%2F" + copy.getParentFile().getName() + "%2Ffloor%20plan.pdf"));
        closed(address.replace("/floor%20plan.pdf", ""));

        // The next call removes a copy after a day.
        assert copied() == 1;
        assert copy.getParentFile().setLastModified(System.currentTimeMillis() - 90_000_000L);
        Intent titled = show("app:/data/papers/floor plan.pdf", "Ground floor");
        assert titled.data.getLastPathSegment().equals("Ground floor.pdf") && copied() == 1;

        app.hasViewer = false;
        Files.writeString(papers.resolve("drawing.zzz"), "x");
        Intent chooser = show("app:/data/papers/drawing.zzz", "");
        assert chooser.chooser && chooser.flags == 1;
        assert chooser.type.equals("application/octet-stream");
        app.hasViewer = true;
    }

    private void refuses() throws Exception {
        Path data = papers.getParent();
        Files.writeString(data.resolve("secret.pdf"), "x");
        Files.createDirectories(data.resolve("papers-old"));
        Files.writeString(data.resolve("papers-old/plan.pdf"), "x");
        Files.createSymbolicLink(papers.resolve("link.pdf"), data.resolve("secret.pdf"));
        Files.createSymbolicLink(papers.resolve("up"), data);
        Path large = papers.resolve("large.pdf");
        try (var file = new RandomAccessFile(large.toFile(), "rw")) {
            file.setLength((16 << 20) + 1);
        }
        int before = copied();
        for (String path : List.of(
                "", "app:/data/secret.pdf", "app:/data/papers-old/plan.pdf", "app:/data/papers/../secret.pdf",
                "app:/data/papers/link.pdf", "app:/data/papers/up/secret.pdf", "app:/data/papers/large.pdf",
                "app:/data/papers/missing.pdf", "app:/data/papers", "/data/papers/floor plan.pdf")) {
            assert show(path, "") == null : "showed " + path;
        }
        assert copied() == before : "a refused call left a copy";
        try (var file = new RandomAccessFile(large.toFile(), "rw")) {
            file.setLength(16 << 20);
        }
        Intent whole = show("app:/data/papers/large.pdf", "");
        assert provider.openFile(whole.data, "r").file().length() == 16 << 20;
    }

    private void keepsTheOrder() throws Exception {
        int before = app.launches.size();
        OpenUrlNative.launches = new String[] {"\u0001app:/data/papers/floor plan.pdf\0", "https://example.com"};
        OpenUrlKt.drainActions(app, 1, 1, () -> true);
        app.runNext();
        assert app.launches.size() == before : "the link did not wait for the file";
        app.runNext();
        assert app.launches.size() == before + 2;
        assert app.launches.get(before).type.equals("application/pdf");

        int kept = copied();
        ShowFileKt.showFile(app, "\u0001app:/data/papers/floor plan.pdf\0", () -> false);
        app.runNext();
        assert app.launches.size() == before + 2;
        for (int wait = 0; copied() != kept; wait++) {
            assert wait < 2000 : "a retired call left its copy";
            Thread.sleep(10);
        }
    }

    private void names() {
        var names = List.of(
            List.of("", "plan.pdf", "plan.pdf"), List.of("Plan.PDF", "plan.pdf", "Plan.PDF"),
            List.of("Report 1.2", "plan.pdf", "Report 1.2.pdf"), List.of("a/../b\n", "plan.pdf", "a..b.pdf"),
            List.of("..", "plan.pdf", "plan.pdf"), List.of("Notes", "notes", "Notes"));
        for (var row : names) {
            String name = ShowFileKt.shownName(row.get(0), row.get(1));
            assert name.equals(row.get(2)) : row + " gave " + name;
        }
        assert ShowFileKt.shownName("x".repeat(300), "a.pdf").length() == 84;
    }
}
