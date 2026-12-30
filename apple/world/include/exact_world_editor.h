/* The input method replaces its entire draft or commits once. Text is UTF-8.
   An empty commit cancels. Delete removes one scalar beside the cursor. */
bool exact_world_surface_text(ExactWorldHandle *handle, const uint8_t *text, size_t len, bool marked);
bool exact_world_surface_delete(ExactWorldHandle *handle, bool forward);

/* The insertion point in canvas points, as x, y and line height. */
bool exact_world_surface_cursor(ExactWorldHandle *handle, float *out);
