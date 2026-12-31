package dev.exact.shell;

import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/** One per mounted surface. A hidden surface keeps its requests until it draws again. */
public final class ModelDownloads implements AutoCloseable {
    public interface Reply {
        void finish(boolean shown, String error);
    }

    private static final int CHUNK = 32 << 10;
    private static final int LIMIT = 96 << 20;
    private static final String CLOSED = "Model preview closed.";
    private final ExactWorldSurface surface;
    private final HashMap<String, Request> active = new HashMap<>();
    // Keep only one bundle in flight, including while JNI waits for a frame.
    private final ScheduledThreadPoolExecutor worker = new ScheduledThreadPoolExecutor(1);
    private final ScheduledThreadPoolExecutor timer = new ScheduledThreadPoolExecutor(1);
    private boolean closed;

    public ModelDownloads(ExactWorldSurface surface) {
        this.surface = surface;
        worker.setRemoveOnCancelPolicy(true);
        timer.setRemoveOnCancelPolicy(true);
    }

    /** Supply a direct HTTPS URL or null to clear. Replies may run on any calling or worker thread. */
    public void send(String place, URL url, Reply reply) {
        Request previous = null;
        String refusal = null;
        synchronized (active) {
            if (closed) {
                refusal = CLOSED;
            } else if (place == null || place.isEmpty()) {
                refusal = "Name a model place reserved by the game.";
            } else if (url != null && !"https".equals(url.getProtocol())) {
                refusal = "Supply an HTTPS model URL.";
            } else if (active.size() == 2 && !active.containsKey(place)) {
                refusal = "Wait for one of the two model places to finish.";
            } else {
                Request request = new Request(place, url, reply);
                previous = active.put(place, request);
                if (previous != null) previous.cancel();
                request.job = worker.schedule(request, 0, TimeUnit.SECONDS);
            }
        }
        if (previous != null) previous.reply.finish(false, "Model request replaced.");
        if (refusal != null) reply.finish(false, refusal);
    }

    @Override public void close() {
        ArrayList<Request> pending;
        synchronized (active) {
            if (closed) return;
            closed = true;
            pending = new ArrayList<>(active.values());
            active.clear();
            for (Request request : pending) request.cancel();
            timer.shutdown();
            worker.shutdown();
        }
        for (Request request : pending) request.reply.finish(false, CLOSED);
    }

    private final class Request implements Runnable {
        final String place;
        final URL url;
        final Reply reply;
        ScheduledFuture<?> job;
        ScheduledFuture<?> deadline;
        HttpURLConnection connection;

        Request(String place, URL url, Reply reply) {
            this.place = place;
            this.url = url;
            this.reply = reply;
        }

        // Called under the map lock. Disconnect can block behind a read.
        void cancel() {
            job.cancel(false);
            if (deadline != null) deadline.cancel(false);
            if (connection != null) timer.execute(connection::disconnect);
        }

        void expire() {
            synchronized (active) {
                if (active.get(place) != this || deadline == null) return;
                active.remove(place);
                cancel();
            }
            reply.finish(false, "Model download exceeded 30 seconds.");
        }

        @Override public void run() {
            boolean shown = false;
            String error = null;
            try {
                byte[] bytes = url == null ? null : download();
                synchronized (active) {
                    if (active.get(place) != this) return;
                    if (deadline != null) deadline.cancel(false);
                    deadline = null;
                }
                shown = WorldModels.send(surface, place, bytes);
            } catch (IOException | RuntimeException failure) {
                error = failure.getMessage();
                if (error == null) error = "Could not load the model.";
            }
            synchronized (active) {
                if (active.get(place) != this) return;
                active.remove(place);
                if (deadline != null) deadline.cancel(false);
            }
            reply.finish(shown, error);
        }

        byte[] download() throws IOException {
            HttpURLConnection source = (HttpURLConnection) url.openConnection();
            try {
                source.setInstanceFollowRedirects(false);
                source.setConnectTimeout(30000);
                source.setReadTimeout(30000);
                source.setRequestProperty("Accept-Encoding", "identity");
                synchronized (active) {
                    if (active.get(place) != this) throw new IOException(CLOSED);
                    connection = source;
                    deadline = timer.schedule(this::expire, 30, TimeUnit.SECONDS);
                }
                int status = source.getResponseCode();
                if (status != 200) throw new IOException("Expected HTTP 200, received " + status + ".");
                long length = source.getContentLengthLong();
                if (length > LIMIT) throw tooLarge();
                try (InputStream input = source.getInputStream()) {
                    return read(input, (int) length);
                }
            } finally {
                synchronized (active) { connection = null; }
                source.disconnect();
            }
        }

        byte[] read(InputStream input, int length) throws IOException {
            // A growing contiguous buffer can double past the limit before JNI copies it.
            ArrayList<byte[]> chunks = new ArrayList<>();
            int size = 0;
            while (true) {
                synchronized (active) {
                    if (active.get(place) != this) throw new IOException(CLOSED);
                }
                if (size == LIMIT) {
                    if (input.read() != -1) throw tooLarge();
                    break;
                }
                int offset = size % CHUNK;
                if (offset == 0) chunks.add(new byte[CHUNK]);
                byte[] chunk = chunks.get(chunks.size() - 1);
                int count = input.read(chunk, offset, chunk.length - offset);
                if (count < 0) break;
                size += count;
                if (length >= 0 && size > length) throw new IOException("Incorrect model length.");
            }
            if (length >= 0 && length != size) throw new IOException("Incomplete model bundle.");
            byte[] bytes = new byte[size];
            int at = 0;
            for (byte[] chunk : chunks) {
                int count = Math.min(chunk.length, size - at);
                System.arraycopy(chunk, 0, bytes, at, count);
                at += count;
            }
            return bytes;
        }

        IOException tooLarge() {
            return new IOException("Load a model bundle of at most 96 MiB.");
        }
    }
}
