//! Every widget that opens a popup stays tinted while the popup is shown and
//! is back to rest once it closes, however it closes. A press inside that
//! chooses nothing does not close it.
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use origiri_hyohon::{Condition, Findings, Frame, Hyohon, Observation, Pixels, Stage};
use slint::platform::{Key, PointerEventButton, WindowEvent};

/// The picture of each frame.
#[derive(Clone, Default)]
struct Pictures(Arc<Mutex<BTreeMap<String, Pixels>>>);

impl Observation for Pictures {
    fn rule(&self) -> &'static str {
        "popup-open-pictures"
    }

    fn observe(&self, frame: &Frame<'_>, _findings: &mut Findings<'_>) {
        if let Ok(dir) = std::env::var("POPUP_OPEN_PICTURES") {
            let path = PathBuf::from(dir).join(format!("{}.png", frame.key));
            frame.pixels.write_png(&path).expect("write picture");
        }
        let mut pictures = self.0.lock().unwrap();
        pictures.insert(frame.key.clone(), frame.pixels.clone());
    }
}

/// The part of each trigger that opens its popup: a name, and its center in
/// the fixture.
const TRIGGERS: &[(&str, (f32, f32))] = &[
    ("dropdown", (150.0, 16.0)),
    ("popover", (10.0, 66.0)),
    ("menu", (15.0, 115.0)),
    ("adaptive-toggle", (50.0, 166.0)),
    ("option-toggle", (108.0, 216.0)),
    ("option-group", (50.0, 266.0)),
    ("overflow-tabs", (90.0, 318.0)),
    ("header-menu", (62.0, 365.0)),
    ("collapsible-field", (16.0, 416.0)),
    ("time", (284.0, 466.0)),
    ("date", (284.0, 516.0)),
    ("side-title", (19.0, 569.0)),
];

/// An empty spot no popup reaches.
const AWAY: (f32, f32) = (780.0, 780.0);

#[derive(Clone, Copy, Debug)]
enum Close {
    Outside,
    Trigger,
    Escape,
}

/// Clicks a trigger, closes its popup if told to, and leaves with the pointer.
struct Open {
    trigger: &'static str,
    at: (f32, f32),
    close: Option<Close>,
}

fn move_to(stage: &Stage, (x, y): (f32, f32)) {
    let position = slint::LogicalPosition::new(x, y);
    let moved = WindowEvent::PointerMoved { position };
    stage.window().dispatch_event(moved);
    stage.advance(16);
}

fn click(stage: &Stage, at: (f32, f32)) {
    move_to(stage, at);
    let position = slint::LogicalPosition::new(at.0, at.1);
    let button = PointerEventButton::Left;
    let window = stage.window();
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    stage.advance(16);
}

impl Condition for Open {
    fn label(&self) -> String {
        match self.close {
            None => self.trigger.to_string(),
            Some(close) => format!("{}-{close:?}", self.trigger),
        }
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        click(stage, self.at);
        match self.close {
            None => {}
            Some(Close::Outside) => click(stage, AWAY),
            Some(Close::Trigger) => click(stage, self.at),
            Some(Close::Escape) => {
                let text = slint::SharedString::from(Key::Escape);
                let window = stage.window();
                window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                window.dispatch_event(WindowEvent::KeyReleased { text });
            }
        }
        move_to(stage, AWAY);
        // Past the color fades of a button's face.
        stage.advance(500);
        Ok(())
    }
}

/// How much of the 16px square around `at` differs between two pictures.
fn changed(a: &Pixels, b: &Pixels, at: (f32, f32)) -> f32 {
    let (x0, y0) = (at.0 as u32 - 8, at.1 as u32 - 8);
    let differing = (y0..y0 + 16)
        .flat_map(|y| (x0..x0 + 16).map(move |x| (y * a.width + x) as usize))
        .filter(|&i| a.data[i] != b.data[i])
        .count();
    differing as f32 / 256.0
}

#[test]
fn triggers_show_their_open_popup() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let pictures = Pictures::default();
    let states = [
        None,
        Some(Close::Outside),
        Some(Close::Trigger),
        Some(Close::Escape),
    ];
    let probes: Vec<Open> = TRIGGERS
        .iter()
        .flat_map(|&(trigger, at)| states.map(|close| Open { trigger, at, close }))
        .collect();
    Hyohon::new(workspace_root)
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/popup_open")
        .probes(probes)
        .observe(pictures.clone())
        .run()
        .assert_clean();

    let pictures = pictures.0.lock().unwrap();
    let rest = &pictures["PopupOpen"];
    let mut wrong = Vec::new();
    for &(trigger, at) in TRIGGERS {
        let tinted = changed(rest, &pictures[&format!("PopupOpen@{trigger}")], at);
        if tinted < 0.5 {
            wrong.push(format!("{trigger}: not tinted while open ({tinted})"));
        }
        for close in [Close::Outside, Close::Trigger, Close::Escape] {
            let left = changed(
                rest,
                &pictures[&format!("PopupOpen@{trigger}-{close:?}")],
                at,
            );
            if left > 0.0 {
                wrong.push(format!("{trigger}: still changed after {close:?} ({left})"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Opens a popup, presses in it, and leaves with the pointer.
struct Press {
    name: &'static str,
    trigger: (f32, f32),
    at: &'static [(f32, f32)],
    stays: bool,
}

impl Condition for Press {
    fn label(&self) -> String {
        self.name.to_string()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        click(stage, self.trigger);
        for at in self.at {
            click(stage, *at);
        }
        move_to(stage, (1290.0, 790.0));
        stage.advance(500);
        Ok(())
    }
}

/// Where in the fixture the triggers are.
const MENU: (f32, f32) = (14.0, 14.0);
const BAR: (f32, f32) = (414.0, 14.0);
const DROPDOWN: (f32, f32) = (700.0, 14.0);
const TOGGLE: (f32, f32) = (850.0, 14.0);
const COLOR: (f32, f32) = (1014.0, 14.0);

#[test]
fn only_a_choice_or_a_press_outside_closes_a_popup() {
    let press = |name, trigger, at, stays| Press {
        name,
        trigger,
        at,
        stays,
    };
    let presses = || {
        vec![
            press("menu-padding", MENU, &[(60.0, 30.0)], true),
            press("menu-separator", MENU, &[(60.0, 64.0)], true),
            press("menu-disabled", MENU, &[(60.0, 83.0)], true),
            press("menu-radio", MENU, &[(60.0, 111.0)], true),
            press("menu-run", MENU, &[(60.0, 139.0)], false),
            // With its submenu open beside it.
            press("submenu", MENU, &[(60.0, 46.0)], true),
            press(
                "submenu-separator",
                MENU,
                &[(60.0, 46.0), (60.0, 64.0)],
                true,
            ),
            press(
                "submenu-disabled",
                MENU,
                &[(60.0, 46.0), (60.0, 83.0)],
                true,
            ),
            press(
                "submenu-own-disabled",
                MENU,
                &[(60.0, 46.0), (220.0, 50.0)],
                true,
            ),
            press("submenu-run", MENU, &[(60.0, 46.0), (220.0, 80.0)], false),
            press(
                "submenu-beside",
                MENU,
                &[(60.0, 46.0), (220.0, 160.0)],
                false,
            ),
            press("bar-padding", BAR, &[(460.0, 32.0)], true),
            press("bar-disabled", BAR, &[(460.0, 47.0)], true),
            press("bar-separator", BAR, &[(460.0, 64.0)], true),
            press("bar-check", BAR, &[(460.0, 82.0)], true),
            press("bar-run", BAR, &[(460.0, 108.0)], false),
            press("bar-outside", BAR, &[(460.0, 300.0)], false),
            press("dropdown-padding", DROPDOWN, &[(700.0, 34.0)], true),
            press("dropdown-pick", DROPDOWN, &[(700.0, 50.0)], false),
            press("toggle-padding", TOGGLE, &[(850.0, 34.0)], true),
            press("toggle-pick", TOGGLE, &[(850.0, 80.0)], false),
            press("color-wheel", COLOR, &[(1110.0, 130.0)], true),
            press("color-padding", COLOR, &[(1110.0, 31.0)], true),
            press("color-outside", COLOR, &[(900.0, 600.0)], false),
        ]
    };
    let pictures = Pictures::default();
    Hyohon::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/popup_press")
        .probes(presses())
        .observe(pictures.clone())
        .run()
        .assert_clean();

    let pictures = pictures.0.lock().unwrap();
    let rest = &pictures["PopupPress"];
    let mut wrong = Vec::new();
    for press in presses() {
        let shown = &pictures[&format!("PopupPress@{}", press.name)];
        let tinted = changed(rest, shown, press.trigger);
        if (tinted > 0.5) != press.stays {
            wrong.push(format!("{}: open is {}", press.name, !press.stays));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
