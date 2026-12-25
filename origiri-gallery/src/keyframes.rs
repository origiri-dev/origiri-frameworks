//! The Key Frames page: `origiri-keyframes` over a demo animation. This is
//! the seam every application writes: the model's `View` copied into the
//! Slint view's types, the pointer handed to the model, and its requests
//! applied to the application's own key frames (here: the groups themselves).

use std::cell::RefCell;
use std::rc::Rc;

use origiri_keyframes::{
    Button, Group, HandleMode, Interpolation, Key, KeyShape, KeyframeEditor, Mode, Modifiers,
    Request, Track, TrackKind, View, settle,
};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{
    AppWindow, KeyframeCurve, KeyframeData, KeyframeHandle, KeyframeKey, KeyframeRow,
    KeyframeShape, KeyframeValueTick, TimeTick,
};

const DURATION: f64 = 2.0;
const FPS: f64 = 30.0;

struct Demo {
    editor: KeyframeEditor,
    groups: Vec<Group>,
    playhead: f64,
    undo: Vec<Vec<Group>>,
    /// The gesture the last undo step belongs to.
    gesture: Option<u64>,
    next_id: usize,
}

fn demo_groups() -> Vec<Group> {
    use Interpolation::{Bezier, Hold, Linear};
    use TrackKind::{Event, Number, Progress};
    let track = |id: &str, kind, color, keys: &[(f64, f64, Interpolation)]| {
        let mut track = Track {
            id: id.into(),
            label: id.split('.').next_back().unwrap_or(id).into(),
            kind,
            color,
            keys: keys
                .iter()
                .enumerate()
                .map(|(n, (time, value, interpolation))| Key {
                    interpolation: *interpolation,
                    ..Key::new(format!("{id}-{n}"), *time, *value)
                })
                .collect(),
        };
        let shape = track.clone();
        settle(&mut track, &shape);
        track
    };
    let group = |id: &str, label: &str, tracks| Group {
        id: id.into(),
        label: label.into(),
        tracks,
    };
    vec![
        group(
            "body",
            "Body",
            vec![
                track(
                    "body.x",
                    Number,
                    1,
                    &[(0.0, 0.0, Bezier), (1.0, 60.0, Bezier), (2.0, 0.0, Linear)],
                ),
                track(
                    "body.y",
                    Number,
                    2,
                    &[
                        (0.0, 0.0, Bezier),
                        (0.5, -40.0, Bezier),
                        (1.0, 0.0, Hold),
                        (1.5, 10.0, Linear),
                    ],
                ),
            ],
        ),
        group(
            "mouth",
            "Mouth",
            vec![track(
                "mouth.shape",
                Progress,
                3,
                &[(0.2, 0.0, Bezier), (0.6, 1.0, Linear), (1.4, 2.0, Linear)],
            )],
        ),
        group(
            "events",
            "Events",
            vec![track("events.landed", Event, 0, &[(1.0, 0.0, Linear)])],
        ),
    ]
}

impl Demo {
    fn new() -> Self {
        let groups = demo_groups();
        let mut editor = KeyframeEditor::new();
        editor.set_time(DURATION, FPS);
        editor.set_groups(groups.clone());
        editor.set_playhead(Some(0.4));
        editor.select_keys(["body.x-1"]);
        Self {
            editor,
            groups,
            playhead: 0.4,
            undo: Vec::new(),
            gesture: None,
            next_id: 0,
        }
    }

    fn track_mut(&mut self, id: &str) -> Option<&mut Track> {
        self.groups
            .iter_mut()
            .flat_map(|g| &mut g.tracks)
            .find(|t| t.id == id)
    }

    fn apply(&mut self, request: Request) {
        match request {
            Request::Edit { gesture, tracks } => {
                if self.gesture != Some(gesture) {
                    self.undo.push(self.groups.clone());
                    self.gesture = Some(gesture);
                }
                for edit in tracks {
                    if let Some(track) = self.track_mut(&edit.track) {
                        track.keys = edit.keys;
                    }
                }
                self.editor.set_groups(self.groups.clone());
            }
            Request::Insert { track, time } => {
                self.undo.push(self.groups.clone());
                self.next_id += 1;
                let id = format!("added-{}", self.next_id);
                if let Some(track) = self.track_mut(&track) {
                    // A real application evaluates its track here.
                    let before = track.keys.iter().rfind(|k| k.time <= time);
                    let value = before.or(track.keys.first()).map_or(0.0, |k| k.value);
                    let shape = track.clone();
                    track.keys.push(Key::new(id.clone(), time, value));
                    settle(track, &shape);
                }
                self.editor.set_groups(self.groups.clone());
                self.editor.select_keys([id]);
            }
            Request::Seek(time) => {
                self.playhead = time;
                self.editor.set_playhead(Some(time));
            }
        }
    }

    fn command(&mut self, name: &str) -> bool {
        let request = match name {
            "fit" => {
                self.editor.fit();
                None
            }
            "delete" => self.editor.delete_selected(),
            "select-all" => {
                self.editor.select_all();
                None
            }
            "left" => self.editor.nudge(-1),
            "right" => self.editor.nudge(1),
            "escape" => {
                let (cancelled, request) = self.editor.cancel();
                if !cancelled {
                    self.editor.clear_selection();
                }
                request
            }
            "undo" => {
                if let Some(groups) = self.undo.pop() {
                    self.groups = groups;
                    self.gesture = None;
                    self.editor.set_groups(self.groups.clone());
                }
                None
            }
            _ => return false,
        };
        if let Some(request) = request {
            self.apply(request);
        }
        true
    }
}

fn data_of(view: View) -> KeyframeData {
    fn model<T, U: Clone + 'static>(items: Vec<T>, map: impl Fn(T) -> U) -> ModelRc<U> {
        ModelRc::new(VecModel::from(
            items.into_iter().map(map).collect::<Vec<U>>(),
        ))
    }
    let color = |color: Option<usize>| color.map_or(-1, |c| c as i32);
    let (span_start, span_end) = view.selected_span.unwrap_or_default();
    KeyframeData {
        curves_mode: view.mode == Mode::Curves,
        ticks: model(view.ticks, |t| TimeTick {
            x: t.x as f32,
            label: t.label.into(),
        }),
        value_ticks: model(view.value_ticks, |t| KeyframeValueTick {
            y: t.y as f32,
            label: t.label.into(),
        }),
        rows: model(view.rows, |r| KeyframeRow {
            index: r.index as i32,
            y: r.y as f32,
            label: r.label.into(),
            depth: r.depth as i32,
            folds: r.folds,
            folded: r.folded,
            selected: r.selected,
            color: color(r.color),
        }),
        keys: model(view.keys, |k| KeyframeKey {
            x: k.x as f32,
            y: k.y as f32,
            shape: match k.shape {
                KeyShape::Hold => KeyframeShape::Hold,
                KeyShape::Linear => KeyframeShape::Linear,
                KeyShape::Bezier => KeyframeShape::Bezier,
                KeyShape::Event => KeyframeShape::Event,
                KeyShape::Summary => KeyframeShape::Summary,
            },
            color: color(k.color),
            selected: k.selected,
        }),
        curves: model(view.curves, |c| KeyframeCurve {
            path: c.path.into(),
            color: c.color as i32,
        }),
        handles: model(view.handles, |h| KeyframeHandle {
            x: h.x as f32,
            y: h.y as f32,
        }),
        handle_lines: view.handle_lines.into(),
        content_start: view.start as f32,
        content_end: view.end as f32,
        has_playhead: view.playhead.is_some(),
        playhead: view.playhead.unwrap_or_default() as f32,
        has_span: view.selected_span.is_some(),
        span_start: span_start as f32,
        span_end: span_end as f32,
        has_marquee: view.marquee.is_some(),
        marquee_x: view.marquee.map_or(0.0, |m| m.x as f32),
        marquee_y: view.marquee.map_or(0.0, |m| m.y as f32),
        marquee_width: view.marquee.map_or(0.0, |m| m.width as f32),
        marquee_height: view.marquee.map_or(0.0, |m| m.height as f32),
        range_start: view.range_bar.start as f32,
        range_size: view.range_bar.size as f32,
    }
}

fn show(demo: &Demo, app: &AppWindow) {
    let selected = demo.editor.selected();
    app.set_keyframes_data(data_of(demo.editor.view()));
    app.set_keyframes_mode_id(match demo.editor.mode() {
        Mode::Sheet => "sheet".into(),
        Mode::Curves => "curves".into(),
    });
    app.set_keyframes_has_selection(selected.is_some());
    app.set_keyframes_interpolation_id(
        match selected.as_ref().and_then(|s| s.interpolation) {
            Some(Interpolation::Hold) => "hold",
            Some(Interpolation::Linear) => "linear",
            Some(Interpolation::Bezier) => "bezier",
            None => "",
        }
        .into(),
    );
    app.set_keyframes_handles_id(
        match selected.as_ref().and_then(|s| s.handles) {
            Some(HandleMode::Auto) => "auto",
            Some(HandleMode::Aligned) => "aligned",
            Some(HandleMode::Free) => "free",
            None => "",
        }
        .into(),
    );
    app.set_keyframes_status(
        format!(
            "{}   {} selected",
            origiri_timeline::format_time(demo.playhead, FPS),
            selected.map_or(0, |s| s.count)
        )
        .into(),
    );
}

pub fn setup(app: &AppWindow) {
    let demo = Rc::new(RefCell::new(Demo::new()));
    show(&demo.borrow(), app);

    /// Connects a callback to a change of the demo, whose request (if it
    /// makes one) is applied before the page is shown again.
    macro_rules! on {
        ($callback:ident, |$demo:ident $(, $arg:ident)*| $body:expr) => {{
            let (state, weak) = (demo.clone(), app.as_weak());
            app.$callback(move |$($arg),*| {
                let mut state = state.borrow_mut();
                let request: Option<Request> = {
                    let $demo = &mut *state;
                    $body
                };
                if let Some(request) = request {
                    state.apply(request);
                }
                if let Some(app) = weak.upgrade() {
                    show(&state, &app);
                }
            });
        }};
    }
    let held = |shift, ctrl, alt| Modifiers { shift, ctrl, alt };

    on!(on_keyframes_resized, |d, w, h, row| {
        d.editor.set_size(w.into(), h.into(), row.into());
        None
    });
    on!(on_keyframes_pressed, |d, x, y, middle, shift, ctrl, alt| {
        let button = if middle {
            Button::Middle
        } else {
            Button::Primary
        };
        d.editor
            .press(x.into(), y.into(), button, held(shift, ctrl, alt));
        None
    });
    on!(on_keyframes_dragged, |d, x, y, shift, ctrl, alt| {
        d.editor.drag(x.into(), y.into(), held(shift, ctrl, alt))
    });
    on!(on_keyframes_released, |d| d.editor.release());
    on!(on_keyframes_double_clicked, |d, x, y| {
        d.editor.double_click(x.into(), y.into())
    });
    on!(on_keyframes_wheel, |d, x, y, dx, dy, shift, ctrl, alt| {
        d.editor.wheel(
            x.into(),
            y.into(),
            dx.into(),
            dy.into(),
            held(shift, ctrl, alt),
        );
        None
    });
    on!(on_keyframes_ruler_pressed, |d, x, shift, ctrl, alt| {
        d.editor.press_ruler(x.into(), held(shift, ctrl, alt))
    });
    on!(on_keyframes_row_clicked, |d, row, shift, ctrl| {
        d.editor
            .click_row(row.max(0) as usize, held(shift, ctrl, false));
        None
    });
    on!(on_keyframes_row_toggled, |d, row| {
        d.editor.toggle_row(row.max(0) as usize);
        None
    });
    on!(on_keyframes_rows_scrolled, |d, dy| {
        d.editor.scroll_rows(dy.into());
        None
    });
    on!(on_keyframes_range_changed, |d, start, end| {
        d.editor.set_range_bar(start.into(), end.into());
        None
    });
    on!(on_keyframes_mode_picked, |d, id| {
        d.editor.set_mode(if id == "curves" {
            Mode::Curves
        } else {
            Mode::Sheet
        });
        None
    });
    on!(on_keyframes_interpolation_picked, |d, id| {
        d.editor.set_interpolation(match id.as_str() {
            "hold" => Interpolation::Hold,
            "bezier" => Interpolation::Bezier,
            _ => Interpolation::Linear,
        })
    });
    on!(on_keyframes_handles_picked, |d, id| {
        d.editor.set_handles(match id.as_str() {
            "aligned" => HandleMode::Aligned,
            "free" => HandleMode::Free,
            _ => HandleMode::Auto,
        })
    });
    let weak = app.as_weak();
    app.on_keyframes_command(move |name| {
        let mut demo = demo.borrow_mut();
        let handled = demo.command(&name);
        if let Some(app) = weak.upgrade() {
            show(&demo, &app);
        }
        handled
    });
}
