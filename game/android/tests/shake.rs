//! A shake from the shell reaches the world as one device event, and only in front.
use exact_android_shell::{Input, Lifecycle, ShellCrossing};
use exact_game_android::{posted, AndroidEvent, AndroidInputAdapter};
use exact_game_host::{HostTime, WallTime, MAX_INPUTS};
use exact_game_hosted::DeviceEvent;
use exact_game_mount::Posted;

const SHAKE: Input = Input::Shake { at_ns: 5 };

#[test]
fn a_shake_crosses_to_the_world_at_its_time() {
    let (main, mut frame) = ShellCrossing::<()>::new().split();
    main.lifecycle(Lifecycle::Resume, 1, 1);
    main.lifecycle(Lifecycle::WindowFocus(true), 2, 2);
    frame.drain();
    assert!(main.input(SHAKE));

    let mut adapter = AndroidInputAdapter::new(1.0);
    for input in frame.drain().inputs {
        adapter.on_shell_input(input);
    }
    assert_eq!(adapter.drain(), [], "a shake before the world has focus");

    adapter.set_resumed(true, HostTime(1), WallTime(1));
    adapter.set_window_focused(true, HostTime(2), WallTime(2));
    adapter.on_shell_input(SHAKE);
    let [shake] = adapter.drain().try_into().unwrap();
    assert_eq!(shake, AndroidEvent::Shake { at: HostTime(5) });
    let Posted::Device { at, event } = posted(shake) else {
        panic!("a shake is a device event");
    };
    assert_eq!((at, event), (HostTime(5), DeviceEvent::Shake));

    for _ in 0..=MAX_INPUTS {
        adapter.on_shell_input(SHAKE);
    }
    assert_eq!(adapter.drain().len(), MAX_INPUTS);
}
