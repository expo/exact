/* Passes the canvas's arguments: for each its name, its type and its value, each a
   little-endian uint32_t length and that many bytes. The surface hears them once before its
   next draw, and not at all when none has changed. */
void exact_world_set_args(ExactWorldHandle *handle, const uint8_t *args, size_t args_len);

/* Takes the oldest message that the surface sent. Returns false when none waits, or when
   out_cap is under 65536. */
bool exact_world_take_message(
    ExactWorldHandle *handle,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_len);
