package android.view;

import android.content.Context;
import android.widget.TextView;

/** Every layout it opens is one text. */
public class LayoutInflater {
    private final Context context;
    private LayoutInflater(Context context) { this.context = context; }
    public static LayoutInflater from(Context context) { return new LayoutInflater(context); }
    public View inflate(int layout, ViewGroup parent, boolean attach) {
        TextView row = new TextView(context);
        if (layout == android.R.layout.simple_list_item_single_choice) {
            // Android 10 fixes the row at the theme's preferred height.
            row.setLayoutParams(new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 84));
        }
        return row;
    }
}
