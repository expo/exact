package android.text;

public class TextDirectionHeuristics {
    public static final TextDirectionHeuristic RTL = (text, start, count) -> true;
    public static final TextDirectionHeuristic FIRSTSTRONG_LTR = (text, start, count) -> {
        for (int i = start; i < start + count; i++) {
            switch (Character.getDirectionality(text.charAt(i))) {
                case Character.DIRECTIONALITY_LEFT_TO_RIGHT: return false;
                case Character.DIRECTIONALITY_RIGHT_TO_LEFT, Character.DIRECTIONALITY_RIGHT_TO_LEFT_ARABIC: return true;
                default:
            }
        }
        return false;
    };
}
