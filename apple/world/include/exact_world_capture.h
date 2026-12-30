/* On success, receive one completed picture on any thread. Pixels are premultiplied BGRA8
   rows borrowed for the call, or null when the frame failed or the surface ended. */
bool exact_world_capture(ExactWorldHandle *handle, uintptr_t context,
                         void (*receive)(uintptr_t, uint32_t, uint32_t, const uint8_t *));
