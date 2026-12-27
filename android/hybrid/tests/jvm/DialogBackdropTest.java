package exact.android;

import android.content.Context;
import android.graphics.drawable.ColorDrawable;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.List;

/** The window of a dialog covers the page in the colour of the dialog's `::backdrop`. */
final class DialogBackdropTest {
    private static final float DIM = ExactDialogHost.DEFAULT_SHEET_DIM;

    private DialogBackdropTest() {}

    private static ExactDialogHost.DialogSpec dialog(DialogBackdrop backdrop) {
        ExactDialogHost.DialogSpec spec =
                new ExactDialogHost.DialogSpec(1, 1, 3, true, 2, 1, 0, 0, "", "", "", List.of());
        spec.backdrop = backdrop;
        return spec;
    }

    private static void expect(Window window, int color, float dim, int blur, String label) {
        int shown = ((ColorDrawable) window.backgroundForTest).getColor();
        if (shown != color || window.dimForTest != dim) {
            throw new AssertionError(label + ": " + Integer.toHexString(shown) + " over " + window.dimForTest);
        }
        if (android.os.Build.VERSION.SDK_INT < 31) return;
        WindowManager.LayoutParams attributes = window.getAttributes();
        boolean blurs = (attributes.flags & WindowManager.LayoutParams.FLAG_BLUR_BEHIND) != 0;
        if (attributes.getBlurBehindRadius() != blur || blurs != blur > 0) {
            throw new AssertionError(label + ": blur " + attributes.getBlurBehindRadius());
        }
    }

    static void run() {
        for (int level : new int[]{29, 36}) {
            SdkLevel.at(level, () -> {
                Context context = new Context();
                float density = context.getResources().getDisplayMetrics().density;
                Window window = new Window(new View(context));
                DialogBackdropKt.dim(window, DIM, dialog(null));
                expect(window, 0, DIM, 0, "a dialog without a backdrop on API " + level);
                ExactDialogHost.DialogSpec spec = dialog(new DialogBackdrop(0x80112233, 8f));
                DialogBackdropKt.dim(window, DIM, spec);
                expect(window, 0x80112233, 0f, Math.round(8 * density), "a backdrop on API " + level);
                DialogBackdropKt.dim(window, DIM / 2, spec);
                expect(window, 0x40112233, 0f, Math.round(8 * density), "a Back gesture on API " + level);
            });
        }
        ByteBuffer tail = ByteBuffer.allocate(10).order(ByteOrder.LITTLE_ENDIAN);
        tail.put((byte) 1).putInt(0x80112233).putFloat(8f).put((byte) 0).flip();
        DialogBackdrop read = DialogBackdropKt.readDialogBackdrop(tail);
        if (!new DialogBackdrop(0x80112233, 8f).equals(read) || DialogBackdropKt.readDialogBackdrop(tail) != null) {
            throw new AssertionError("read " + read);
        }
        System.out.println("DialogBackdropTest passed");
    }
}
