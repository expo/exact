package android.view

/** A key of a layout on which AltGr+E gives `€`, and `´` (75) is dead. */
class KeyEvent(
    val action: Int,
    val keyCode: Int,
    val deviceId: Int = 1,
    val repeatCount: Int = 0,
    val metaState: Int = 0,
) {
    val isShiftPressed get() = metaState and META_SHIFT_ON != 0
    val isAltPressed get() = metaState and META_ALT_ON != 0
    val isCtrlPressed get() = metaState and 0x1000 != 0
    val isMetaPressed get() = metaState and 0x10000 != 0
    val unicodeChar get() = getUnicodeChar(metaState)

    fun getUnicodeChar(meta: Int): Int = when {
        meta and 0x11000 != 0 -> 0
        meta and META_ALT_ON != 0 -> if (keyCode == 33) '€'.code else 0
        keyCode == 75 -> KeyCharacterMap.COMBINING_ACCENT or 0xb4
        keyCode in KEYCODE_A..KEYCODE_Z -> (if (meta and META_SHIFT_ON != 0) 'A' else 'a').code + keyCode - KEYCODE_A
        else -> 0
    }

    companion object {
        const val ACTION_DOWN = 0
        const val ACTION_UP = 1
        const val META_SHIFT_ON = 1
        const val META_SHIFT_MASK = 0xc1
        const val META_ALT_ON = 2
        const val META_CAPS_LOCK_ON = 0x100000
        const val META_NUM_LOCK_ON = 0x200000
        const val KEYCODE_BACK = 4
        const val KEYCODE_0 = 7
        const val KEYCODE_9 = 16
        const val KEYCODE_DPAD_UP = 19
        const val KEYCODE_DPAD_DOWN = 20
        const val KEYCODE_DPAD_LEFT = 21
        const val KEYCODE_DPAD_RIGHT = 22
        const val KEYCODE_DPAD_CENTER = 23
        const val KEYCODE_A = 29
        const val KEYCODE_Z = 54
        const val KEYCODE_COMMA = 55
        const val KEYCODE_PERIOD = 56
        const val KEYCODE_ALT_LEFT = 57
        const val KEYCODE_ALT_RIGHT = 58
        const val KEYCODE_SHIFT_LEFT = 59
        const val KEYCODE_SHIFT_RIGHT = 60
        const val KEYCODE_TAB = 61
        const val KEYCODE_SPACE = 62
        const val KEYCODE_ENTER = 66
        const val KEYCODE_DEL = 67
        const val KEYCODE_GRAVE = 68
        const val KEYCODE_MINUS = 69
        const val KEYCODE_EQUALS = 70
        const val KEYCODE_LEFT_BRACKET = 71
        const val KEYCODE_RIGHT_BRACKET = 72
        const val KEYCODE_BACKSLASH = 73
        const val KEYCODE_SEMICOLON = 74
        const val KEYCODE_APOSTROPHE = 75
        const val KEYCODE_SLASH = 76
        const val KEYCODE_PAGE_UP = 92
        const val KEYCODE_PAGE_DOWN = 93
        const val KEYCODE_ESCAPE = 111
        const val KEYCODE_FORWARD_DEL = 112
        const val KEYCODE_CTRL_LEFT = 113
        const val KEYCODE_CTRL_RIGHT = 114
        const val KEYCODE_CAPS_LOCK = 115
        const val KEYCODE_META_LEFT = 117
        const val KEYCODE_META_RIGHT = 118
        const val KEYCODE_MOVE_HOME = 122
        const val KEYCODE_MOVE_END = 123
        const val KEYCODE_INSERT = 124
        const val KEYCODE_F1 = 131
        const val KEYCODE_F12 = 142
        const val KEYCODE_NUMPAD_0 = 144
        const val KEYCODE_NUMPAD_9 = 153
        const val KEYCODE_NUMPAD_DIVIDE = 154
        const val KEYCODE_NUMPAD_MULTIPLY = 155
        const val KEYCODE_NUMPAD_SUBTRACT = 156
        const val KEYCODE_NUMPAD_ADD = 157
        const val KEYCODE_NUMPAD_DOT = 158
        const val KEYCODE_NUMPAD_ENTER = 160

        fun getDeadChar(accent: Int, character: Int) = if (accent == 0xb4 && character == 'e'.code) 'é'.code else 0
    }
}

class KeyCharacterMap {
    companion object {
        const val COMBINING_ACCENT = 1 shl 31
        const val COMBINING_ACCENT_MASK = COMBINING_ACCENT.inv()
    }
}
