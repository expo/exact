package android.os;

import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.IOException;

/** Java cannot copy a descriptor, so this keeps the rest of the file, and leaves the position as it was. */
public class ParcelFileDescriptor {
    public final byte[] rest;

    private ParcelFileDescriptor(byte[] rest) {
        this.rest = rest;
    }

    public static ParcelFileDescriptor dup(FileDescriptor from) throws IOException {
        var channel = new FileInputStream(from).getChannel();
        long position = channel.position();
        var rest = new byte[(int) (channel.size() - position)];
        channel.read(java.nio.ByteBuffer.wrap(rest), position);
        return new ParcelFileDescriptor(rest);
    }
}
