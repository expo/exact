use super::*;
use crate::desktop::{
    layers::tests::{in_window, Hand},
    origin::tests::{channels, device, target, wait_for, Pages},
    screen::tests::facts::font,
    worker, LaunchUrl,
};
use x11rb::{
    connection::Connection,
    protocol::randr::{ConnectionExt, ModeFlag, ModeInfo, Rotation, SetConfig},
};

const RECORD: &str = "type Turn = { orientationType: string, orientationAngle: number }\n";
const READ: &str = "  resource at = exactViewport() as shape Turn\n";
const SHOW: &str = "text `${at.orientationType} ${at.orientationAngle}`";

fn page(data: &str, rows: &str) -> String {
    format!("{RECORD}{data}component App:\n{READ}  view:\n    column:\n      {SHOW}{rows}\n")
}

/// The display turns through its four positions and the size of the window stays the same.
fn turns(input: &Sender<Action>, pages: &mut Pages) {
    for (quarters, wide, expected) in [
        (0, true, "landscape-primary 0"),
        (1, false, "portrait-primary 90"),
        (2, true, "landscape-secondary 180"),
        (3, false, "portrait-secondary 270"),
    ] {
        let turn = Action::Turned(orientation::display(quarters, wide));
        input.send(turn).unwrap();
        let frame = wait_for(input, pages, |f| target(f, expected).is_some());
        input.send(Action::Presented(frame.receipt.id)).unwrap();
    }
}

#[test]
fn a_page_and_a_collection_follow_the_turns_of_their_display() {
    let notes = "type Note = { id: string, title: string }\ncollection notes: Note key id origin:\n  order (id)\n";
    let rows = "\n      list virtualized=true height=100 estimated-item-height=48:\n        for note in notes:\n          row height=48:\n            text note.title";
    let root = tempfile::tempdir().unwrap();
    device(root.path(), &page(notes, rows), LaunchUrl::default(), turns);

    let plan = contract::compile(&page("", "")).unwrap();
    let (channels, mut pages) = channels(
        LaunchUrl::default(),
        #[cfg(feature = "commands")]
        false,
    );
    let input = channels.input.clone();
    let work = worker::work::<false, _, ()>(plan, false, Default::default(), |_| {
        Ok((Default::default(), (), ()))
    });
    let worker = std::thread::spawn(move || work(font(), channels));
    input.send(Action::Size(540, 480)).unwrap();
    turns(&input, &mut pages);
    input.send(Action::End).unwrap();
    worker.join().unwrap().unwrap();
}

#[test]
fn a_display_without_a_name_does_not_take_the_turn_of_another() {
    let output = |name: &str, screen| Output {
        name: name.into(),
        screen,
    };
    let two = [output("A", 1), output("B", 2)];
    let screen = |outputs, shown, name| find(outputs, shown, name).map(|o| o.screen);
    assert_eq!(screen(&two, true, Some("B")), Some(2));
    assert_eq!(screen(&two, true, Some("C")), None);
    // A compositor may give no names. The only display is then still known.
    let unnamed = [output("", 1), output("", 2)];
    assert_eq!(screen(&unnamed, true, None), None);
    assert_eq!(screen(&unnamed[1..], true, None), Some(2));
    // The window is not on a display yet.
    assert_eq!(screen(&two, false, None), Some(1));
}

/// Give the only output of the display this size, as a settings panel does.
fn resize(server: &x11::Server, (width, height): (u16, u16)) {
    let (x, root) = (&server.connection, server.root);
    let all = x.randr_get_screen_resources_current(root).unwrap();
    let all = all.reply().unwrap();
    let (crtc, at) = (all.crtcs[0], all.config_timestamp);
    let lit = x.randr_get_crtc_info(crtc, at).unwrap().reply().unwrap();
    let known = all
        .modes
        .iter()
        .find(|m| (m.width, m.height) == (width, height));
    let mode = known.map_or_else(
        || {
            let name = format!("{width}x{height}");
            let info = ModeInfo {
                width,
                height,
                name_len: name.len() as u16,
                mode_flags: ModeFlag::default(),
                ..all.modes[0]
            };
            let made = x.randr_create_mode(root, info, name.as_bytes()).unwrap();
            let mode = made.reply().unwrap().mode;
            let added = x.randr_add_output_mode(lit.outputs[0], mode).unwrap();
            added.check().unwrap();
            mode
        },
        |known| known.id,
    );
    let set = x
        .randr_set_crtc_config(crtc, 0, at, 0, 0, mode, Rotation::ROTATE0, &lit.outputs)
        .unwrap();
    assert_eq!(set.reply().unwrap().status, SetConfig::SUCCESS);
}

#[test]
#[ignore = "requires an X11 display"]
fn a_display_that_changes_its_shape_tells_the_app_once() {
    let name = "turn::tests::a_display_that_changes_its_shape_tells_the_app_once";
    let plan = contract::compile(&page("", "")).unwrap();
    in_window(name, plan, async {
        let hand = Hand::opened("landscape-primary 0").await;
        let window = &hand.0;
        let server = x11::Server::open(&WidgetExt::display(window).name()).unwrap();
        let outputs = server.outputs().unwrap();
        let [output] = &outputs[..] else {
            panic!("{outputs:?}");
        };
        let monitor = WidgetExt::display(window)
            .monitor_at_surface(&window.surface().unwrap())
            .unwrap();
        assert_eq!(monitor.connector().as_deref(), Some(output.name.as_str()));

        let (input, heard) = mpsc::channel();
        assert_eq!(follow(window, input), orientation::display(0, true));
        // A virtual display cannot grow past its first size.
        let first = server.connection.setup().roots[0].clone();
        let (width, height) = (first.width_in_pixels, first.height_in_pixels);
        for (size, shown, wide) in [
            ((height / 4 * 3, height), "portrait-primary 0", false),
            ((width, height), "landscape-primary 0", true),
        ] {
            resize(&server, size);
            hand.shows(shown).await;
            let turns: Vec<_> = heard.try_iter().collect();
            let expected = orientation::display(0, wide);
            assert!(
                matches!(turns[..], [Action::Turned(turn)] if turn == expected),
                "{} turns",
                turns.len()
            );
        }
        window.close();
    });
}
