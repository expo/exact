package dev.exact.shell;

import java.io.*;
import java.net.*;
import java.util.concurrent.*;

final class ModelDownloadsTest {
    static final class Transfer extends HttpURLConnection {
        final CountDownLatch started = new CountDownLatch(1);
        final CountDownLatch stopped = new CountDownLatch(1);
        final byte[] body;
        long length = -1;
        int status = 200;
        public long getContentLengthLong() { return length; }
        Transfer(byte[] body) {
            super(null);
            this.body = body;
        }
        URL address() throws IOException {
            return new URL(null, "https://localhost/model", new URLStreamHandler() {
                protected URLConnection openConnection(URL url) { return Transfer.this; }
            });
        }
        public void connect() {}
        public boolean usingProxy() { return false; }
        public void disconnect() { stopped.countDown(); }
        public int getResponseCode() { return getInstanceFollowRedirects() ? 302 : status; }
        public InputStream getInputStream() {
            started.countDown();
            if (body == null) await(stopped);
            return new ByteArrayInputStream(body == null ? new byte[]{9} : body);
        }
    }

    static void await(CountDownLatch event) {
        try {
            if (!event.await(10, TimeUnit.SECONDS)) throw new AssertionError("missing event");
        } catch (InterruptedException e) { throw new AssertionError(e); }
    }

    static void exercise(ExactWorldSurface surface) throws Exception {
        BlockingQueue<String> replies = new LinkedBlockingQueue<>();
        BlockingQueue<String> replaced = new LinkedBlockingQueue<>();
        Transfer first = new Transfer(null);
        Transfer last = new Transfer(null);
        ModelDownloads requests = new ModelDownloads(surface);
        try {
            requests.send("stage", first.address(), (shown, error) -> replaced.add("first " + error));
            await(first.started);
            requests.send("stage", new Transfer(new byte[]{0, -1, 1}).address(),
                    (shown, error) -> replies.add("load " + shown + " " + error));
            await(first.stopped);
            expect(replaced, "first Model request replaced.");
            expect(replies, "load true null");
            requests.send("stage", null, (shown, error) -> replies.add("clear " + shown + " " + error));
            expect(replies, "clear false null");
            if (!replaced.isEmpty()) throw new AssertionError("duplicate reply");
            Transfer oversized = new Transfer(new byte[0]);
            oversized.length = (96 << 20) + 1;
            requests.send("stage", oversized.address(), (shown, error) -> replies.add(error));
            expect(replies, "Load a model bundle of at most 96 MiB.");
            if (oversized.started.getCount() == 0) throw new AssertionError("read oversized body");
            Transfer shortFile = new Transfer(new byte[1]);
            shortFile.length = 2;
            requests.send("stage", shortFile.address(), (shown, error) -> replies.add(error));
            expect(replies, "Incomplete model bundle.");
            Transfer redirect = new Transfer(new byte[0]);
            redirect.status = 302;
            requests.send("stage", redirect.address(), (shown, error) -> replies.add(error));
            expect(replies, "Expected HTTP 200, received 302.");
            requests.send("stage", last.address(), (shown, error) -> replies.add("last " + error));
            await(last.started);
        } finally {
            requests.close();
        }
        await(last.stopped);
        expect(replies, "last Model preview closed.");
        requests.close();
        requests.send("stage", null, (shown, error) -> replies.add("late " + error));
        expect(replies, "late Model preview closed.");
    }

    static void expect(BlockingQueue<String> replies, String expected) throws Exception {
        String actual = replies.poll(10, TimeUnit.SECONDS);
        if (!expected.equals(actual)) throw new AssertionError(expected + " got " + actual);
    }
}
