/* A mouse and a keyboard for Weston without a screen, which a test moves with the lines that it writes
 * to the pipe EXACT_INPUT: `move <x> <y>`, `button <code> <0 or 1>` and `key <code> <0 or 1>`. The
 * codes are those of linux/input-event-codes.h. Weston 13 exports what its backends call to report
 * input, and declares it in no public header. */
#include <fcntl.h>
#include <libweston/libweston.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

void weston_seat_init(struct weston_seat *, struct weston_compositor *, const char *);
int weston_seat_init_pointer(struct weston_seat *);
int weston_seat_init_keyboard(struct weston_seat *, struct xkb_keymap *);
void notify_motion(struct weston_seat *, const struct timespec *, struct weston_pointer_motion_event *);
void notify_pointer_frame(struct weston_seat *);
void notify_button(struct weston_seat *, const struct timespec *, int32_t, enum wl_pointer_button_state);
void notify_key(struct weston_seat *, const struct timespec *, uint32_t, enum wl_keyboard_key_state,
		enum weston_key_state_update);
void notify_keyboard_focus_in(struct weston_seat *, struct wl_array *, enum weston_key_state_update);

struct input {
	struct weston_seat seat;
	char text[4096];
	size_t held;
};

static void step(struct input *input, const char *line)
{
	struct timespec now;
	double x, y;
	int code, down;

	clock_gettime(CLOCK_MONOTONIC, &now);
	if (sscanf(line, "move %lf %lf", &x, &y) == 2) {
		/* The accelerated way is another one than that of the hand, as with a real mouse. */
		struct weston_pointer_motion_event event = {
			.mask = WESTON_POINTER_MOTION_REL | WESTON_POINTER_MOTION_REL_UNACCEL,
			.time = now,
			.rel = { .x = x, .y = y },
			.rel_unaccel = { .x = x / 2, .y = y / 2 },
		};
		notify_motion(&input->seat, &now, &event);
		notify_pointer_frame(&input->seat);
	} else if (sscanf(line, "button %d %d", &code, &down) == 2) {
		notify_button(&input->seat, &now, code, down);
		notify_pointer_frame(&input->seat);
	} else if (sscanf(line, "key %d %d", &code, &down) == 2) {
		notify_key(&input->seat, &now, code, down, STATE_UPDATE_AUTOMATIC);
	} else {
		weston_log("weston_input: unknown line %s\n", line);
		abort();
	}
}

static int readable(int fd, uint32_t mask, void *data)
{
	struct input *input = data;
	ssize_t got = read(fd, input->text + input->held, sizeof input->text - 1 - input->held);
	char *line = input->text, *end;

	if (got <= 0)
		return 0;
	input->held += got;
	input->text[input->held] = 0;
	while ((end = strchr(line, '\n'))) {
		*end = 0;
		step(input, line);
		line = end + 1;
	}
	input->held -= line - input->text;
	memmove(input->text, line, input->held);
	return 1;
}

WL_EXPORT int wet_module_init(struct weston_compositor *compositor, int *argc, char *argv[])
{
	struct input *input = calloc(1, sizeof *input);
	/* Open for writing too, so that the pipe stays when the test opens it again. */
	int fd = open(getenv("EXACT_INPUT"), O_RDWR | O_NONBLOCK | O_CLOEXEC);
	struct wl_array keys;

	if (!input || fd < 0)
		return -1;
	weston_seat_init(&input->seat, compositor, "exact-test");
	if (weston_seat_init_pointer(&input->seat) < 0 || weston_seat_init_keyboard(&input->seat, NULL) < 0)
		return -1;
	wl_array_init(&keys);
	notify_keyboard_focus_in(&input->seat, &keys, STATE_UPDATE_AUTOMATIC);
	wl_event_loop_add_fd(wl_display_get_event_loop(compositor->wl_display), fd, WL_EVENT_READABLE, readable, input);
	return 0;
}
