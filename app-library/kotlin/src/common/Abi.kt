// Generated from app-library/tables/capabilities.toml (P15). Edit the table, never this file.
package exact.app

internal object Abi {
    const val VERSION = 1
    const val SESSION = 0L
    const val WASM_LIMIT_RECORDS = 4096
    const val WASM_LIMIT_BYTES = 16777216
    const val WASM_LIMIT_KEPT = 268435456

    const val EXPORT_SOURCE = 1
    const val EXPORT_FUNCTION = 2

    const val EVENT_OPENED = 1
    const val EVENT_CALL = 2
    const val EVENT_DROPPED = 3
    const val EVENT_REPLY = 4
    const val EVENT_REPLY_FAILED = 5
    const val EVENT_KEPT = 6

    const val WORK_ANSWER = 1
    const val WORK_FAIL = 2
    const val WORK_SEND = 3
    const val WORK_KEEP = 4
    const val WORK_RELEASE = 5
    const val WORK_AGAIN = 6
    const val WORK_REOPEN = 7
    const val WORK_ANSWER_VIEW = 8
    const val WORK_ANSWER_HANDLE = 9

    const val TAG_NUMBER = 0
    const val TAG_BOOL = 1
    const val TAG_TEXT = 2
    const val TAG_UNIT = 3
    const val TAG_NONE = 4
    const val TAG_SOME = 5
    const val TAG_LIST = 6
    const val TAG_RECORD = 7
}
