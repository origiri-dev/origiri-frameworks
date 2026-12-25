use super::*;
use crate::view::KeyShape;

const PLAIN: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..PLAIN
};
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..PLAIN
};
const ALT: Modifiers = Modifiers { alt: true, ..PLAIN };
const ROW: f64 = 20.0;

/// Rows: all, body, body.x, body.shape, face, face.landed. 100 px per
/// second from x = 16, 10 frames per second.
fn editor() -> KeyframeEditor {
    let track = |id: &str, kind, keys: &[(f64, f64)]| Track {
        id: id.into(),
        label: id.into(),
        kind,
        color: 0,
        keys: keys
            .iter()
            .enumerate()
            .map(|(n, (time, value))| Key::new(format!("{id}{n}"), *time, *value))
            .collect(),
    };
    let group = |id: &str, tracks| Group {
        id: id.into(),
        label: id.into(),
        tracks,
    };
    let mut editor = KeyframeEditor::new();
    editor.set_time(4.0, 10.0);
    editor.set_size(432.0, 200.0, ROW);
    editor.set_groups(vec![
        group(
            "body",
            vec![
                track(
                    "x",
                    TrackKind::Number,
                    &[(0.0, 0.0), (1.0, 10.0), (2.0, 0.0)],
                ),
                track("shape", TrackKind::Progress, &[(0.0, 0.0), (1.0, 1.0)]),
            ],
        ),
        group(
            "face",
            vec![track("landed", TrackKind::Event, &[(3.0, 0.0)])],
        ),
    ]);
    editor
}

fn x(time: f64) -> f64 {
    16.0 + time * 100.0
}

/// The middle of row `n`.
fn y(row: usize) -> f64 {
    (row as f64 + 0.5) * ROW
}

fn drag(
    editor: &mut KeyframeEditor,
    from: (f64, f64),
    to: (f64, f64),
    m: Modifiers,
) -> Vec<Request> {
    editor.press(from.0, from.1, Button::Primary, m);
    let halfway = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    let mut requests: Vec<Request> = Vec::new();
    requests.extend(editor.drag(halfway.0, halfway.1, m));
    requests.extend(editor.drag(to.0, to.1, m));
    requests.extend(editor.release());
    requests
}

fn times(editor: &KeyframeEditor, track: &str) -> Vec<f64> {
    keys(editor, track)
        .iter()
        .map(|k| (k.time * 1000.0).round() / 1000.0)
        .collect()
}

fn keys(editor: &KeyframeEditor, track: &str) -> Vec<Key> {
    all_tracks(&editor.groups)
        .find(|t| t.id == track)
        .unwrap()
        .keys
        .clone()
}

fn selected(editor: &KeyframeEditor) -> Vec<String> {
    editor.keys.paths()
}

#[test]
fn a_dragged_key_lands_on_a_frame_in_one_undo_step() {
    let mut e = editor();
    let requests = drag(&mut e, (x(1.0), y(2)), (x(1.47), y(2)), PLAIN);
    assert_eq!(times(&e, "x"), [0.0, 1.5, 2.0]);
    let gestures: HashSet<u64> = requests
        .iter()
        .map(|r| match r {
            Request::Edit { gesture, tracks } => {
                assert_eq!(tracks.len(), 1);
                *gesture
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(gestures.len(), 1);
    // The next drag is another step.
    let next = drag(&mut e, (x(1.5), y(2)), (x(1.2), y(2)), PLAIN);
    assert!(matches!(next[0], Request::Edit { gesture, .. } if !gestures.contains(&gesture)));
}

#[test]
fn alt_drags_between_frames() {
    let mut e = editor();
    drag(&mut e, (x(1.0), y(2)), (x(1.47), y(2)), ALT);
    assert_eq!(times(&e, "x"), [0.0, 1.47, 2.0]);
}

#[test]
fn keys_move_together_and_stop_at_zero() {
    let mut e = editor();
    e.select_keys(["x1", "x2"]);
    drag(&mut e, (x(2.0), y(2)), (x(0.0), y(2)), PLAIN);
    assert_eq!(selected(&e), ["x1", "x2"]);
    // x1 stopped at 0, where it replaced x0.
    assert_eq!(times(&e, "x"), [0.0, 1.0]);
    assert_eq!(keys(&e, "x")[0].id, "x1");
}

#[test]
fn a_key_only_replaces_another_when_dropped_on_it() {
    let mut e = editor();
    e.press(x(1.0), y(2), Button::Primary, PLAIN);
    e.drag(x(2.0), y(2), PLAIN);
    assert_eq!(times(&e, "x"), [0.0, 2.0, 2.0]);
    e.drag(x(3.0), y(2), PLAIN);
    e.release();
    assert_eq!(times(&e, "x"), [0.0, 2.0, 3.0]);
    drag(&mut e, (x(3.0), y(2)), (x(2.0), y(2)), PLAIN);
    assert_eq!(times(&e, "x"), [0.0, 2.0]);
    assert_eq!(keys(&e, "x")[1].id, "x1");
}

#[test]
fn escape_puts_dragged_keys_back() {
    let mut e = editor();
    let before = keys(&e, "x");
    e.press(x(1.0), y(2), Button::Primary, PLAIN);
    e.drag(x(1.6), y(2), PLAIN);
    let (cancelled, request) = e.cancel();
    assert!(cancelled);
    let Some(Request::Edit { tracks, .. }) = request else {
        panic!("{request:?}");
    };
    assert_eq!(
        tracks[0].keys.iter().map(|k| k.time).collect::<Vec<_>>(),
        [0.0, 1.0, 2.0]
    );
    assert_eq!(keys(&e, "x").len(), before.len());
    assert_eq!(e.cancel(), (false, None));
}

#[test]
fn a_summary_key_moves_every_key_of_its_time() {
    let mut e = editor();
    drag(&mut e, (x(1.0), y(1)), (x(1.5), y(1)), PLAIN);
    assert_eq!(times(&e, "x"), [0.0, 1.5, 2.0]);
    assert_eq!(times(&e, "shape"), [0.0, 1.5]);
    // The very first row has every group's keys.
    drag(&mut e, (x(0.0), y(0)), (x(0.2), y(0)), PLAIN);
    assert_eq!(times(&e, "x"), [0.2, 1.5, 2.0]);
}

#[test]
fn clicks_select_and_ctrl_toggles() {
    let mut e = editor();
    let click = |e: &mut KeyframeEditor, time: f64, row: usize, m: Modifiers| {
        e.press(x(time), y(row), Button::Primary, m);
        assert_eq!(e.release(), None);
    };
    click(&mut e, 1.0, 2, PLAIN);
    click(&mut e, 2.0, 2, CTRL);
    assert_eq!(selected(&e), ["x1", "x2"]);
    click(&mut e, 1.0, 2, CTRL);
    assert_eq!(selected(&e), ["x2"]);
    click(&mut e, 0.0, 2, SHIFT);
    // A plain click on one of several leaves only that one.
    click(&mut e, 0.0, 2, PLAIN);
    assert_eq!(selected(&e), ["x0"]);
    click(&mut e, 0.5, 2, PLAIN);
    assert!(selected(&e).is_empty());
}

#[test]
fn a_box_selects_the_keys_of_the_rows_it_crosses() {
    let mut e = editor();
    drag(&mut e, (x(0.5), y(2) - 9.0), (x(3.5), y(3) + 5.0), PLAIN);
    assert_eq!(selected(&e), ["shape1", "x1", "x2"]);
    drag(&mut e, (x(2.5), y(5) - 9.0), (x(3.5), y(5) + 5.0), SHIFT);
    assert_eq!(selected(&e), ["landed0", "shape1", "x1", "x2"]);
}

#[test]
fn a_folded_group_is_one_row_that_stands_for_its_tracks() {
    let mut e = editor();
    e.toggle_row(1);
    assert_eq!(e.rows().len(), 4);
    drag(&mut e, (x(0.5), y(1) - 9.0), (x(1.5), y(1) + 5.0), PLAIN);
    assert_eq!(selected(&e), ["shape1", "x1"]);
}

#[test]
fn stretching_scales_the_selected_times_about_the_other_end() {
    let mut e = editor();
    e.select_keys(["x0", "x1", "x2"]);
    assert_eq!(e.press_ruler(x(2.0), PLAIN), None);
    e.drag(x(4.0), 0.0, PLAIN);
    e.release();
    assert_eq!(times(&e, "x"), [0.0, 2.0, 4.0]);
    // Collapsed onto the pivot, one key is left.
    e.press_ruler(x(4.0), PLAIN);
    e.drag(x(0.0), 0.0, PLAIN);
    e.release();
    assert_eq!(times(&e, "x"), [0.0]);
}

#[test]
fn the_ruler_moves_the_playhead_within_the_animation() {
    let mut e = editor();
    assert_eq!(e.press_ruler(x(1.23), PLAIN), Some(Request::Seek(1.2)));
    assert_eq!(e.drag(x(9.0), 0.0, PLAIN), Some(Request::Seek(4.0)));
    assert_eq!(e.release(), None);
}

#[test]
fn double_clicks_insert_on_a_tracks_lane_only() {
    let mut e = editor();
    assert_eq!(
        e.double_click(x(0.52), y(2)),
        Some(Request::Insert {
            track: "x".into(),
            time: 0.5
        })
    );
    assert_eq!(e.double_click(x(0.5), y(1)), None);
    assert_eq!(e.double_click(x(1.0), y(2)), None);
}

fn curves_of_x() -> KeyframeEditor {
    let mut e = editor();
    e.click_row(2, PLAIN);
    e.set_mode(Mode::Curves);
    e
}

fn point(e: &KeyframeEditor, id: &str) -> (f64, f64) {
    let key = keys(e, "x").into_iter().find(|k| k.id == id).unwrap();
    e.handle_position(&key, Handle::default())
}

#[test]
fn curves_show_the_chosen_tracks_and_move_values() {
    let mut e = curves_of_x();
    assert_eq!(e.view().curves.len(), 1);
    let from = point(&e, "x1");
    let to = (from.0 + 50.0, e.values.y_of(4.0));
    drag(&mut e, from, to, PLAIN);
    let key = &keys(&e, "x")[1];
    assert!(
        (key.time - 1.5).abs() < 1e-9 && (key.value - 4.0).abs() < 1e-9,
        "{key:?}"
    );
    // Shift keeps to the main direction.
    let from = point(&e, "x1");
    drag(&mut e, from, (from.0 + 50.0, from.1 + 10.0), SHIFT);
    let key = &keys(&e, "x")[1];
    assert!(
        (key.time - 2.0).abs() < 1e-9 && (key.value - 4.0).abs() < 1e-9,
        "{key:?}"
    );
}

#[test]
fn a_dragged_handle_aligns_the_other_until_alt_breaks_them() {
    let mut e = curves_of_x();
    e.select_all();
    e.set_interpolation(Interpolation::Bezier);
    e.select_keys(["x1"]);
    let handle = |e: &KeyframeEditor, out: bool| {
        let key = keys(e, "x")[1].clone();
        let h = if out { key.handle_out } else { key.handle_in };
        e.handle_position(&key, h)
    };
    let from = handle(&e, true);
    drag(&mut e, from, (from.0, from.1 + 30.0), PLAIN);
    let key = keys(&e, "x")[1].clone();
    assert_eq!(key.handles, HandleMode::Aligned);
    let slope = |h: Handle| h.value / h.time;
    assert!((slope(key.handle_in) - slope(key.handle_out)).abs() < 1e-6);

    let from = handle(&e, false);
    drag(&mut e, from, (from.0 - 5.0, from.1 + 40.0), ALT);
    let broken = keys(&e, "x")[1].clone();
    assert_eq!(broken.handles, HandleMode::Free);
    assert_eq!(broken.handle_out, key.handle_out);
    // A handle never passes the neighboring key.
    let from = handle(&e, true);
    drag(&mut e, from, (from.0 + 900.0, from.1), PLAIN);
    assert!((keys(&e, "x")[1].handle_out.time - 1.0).abs() < 1e-9);
}

#[test]
fn commands_change_the_selected_keys_or_nothing() {
    let mut e = editor();
    assert_eq!(e.delete_selected(), None);
    e.select_keys(["x1", "landed0"]);
    assert!(e.set_interpolation(Interpolation::Hold).is_some());
    assert_eq!(e.set_interpolation(Interpolation::Hold), None);
    assert_eq!(keys(&e, "landed")[0].interpolation, Interpolation::Linear);
    let common = e.selected().unwrap();
    assert_eq!((common.count, common.value), (2, None));
    assert_eq!(common.interpolation, Some(Interpolation::Hold));

    e.nudge(-20);
    assert_eq!(times(&e, "x"), [0.0, 2.0]);
    let Some(Request::Edit { tracks, .. }) = e.delete_selected() else {
        panic!();
    };
    assert_eq!(tracks.len(), 2);
    assert!(
        tracks
            .iter()
            .any(|t| t.track == "landed" && t.keys.is_empty())
    );
    assert!(selected(&e).is_empty());
}

#[test]
fn the_view_marks_each_time_once_on_summary_rows() {
    let mut e = editor();
    e.select_keys(["x1"]);
    let view = e.view();
    assert_eq!(view.rows.len(), 6);
    let on = |row: usize| {
        view.keys
            .iter()
            .filter(move |k| k.y == y(row))
            .collect::<Vec<_>>()
    };
    assert_eq!(on(0).len(), 4);
    assert_eq!(on(1).len(), 3);
    assert!(
        on(1)
            .iter()
            .all(|k| k.shape == KeyShape::Summary && !k.selected)
    );
    assert_eq!(on(5)[0].shape, KeyShape::Event);
    assert!(view.keys.last().unwrap().selected);
}

#[test]
fn selections_survive_new_groups_only_for_keys_that_still_exist() {
    let mut e = editor();
    e.select_keys(["x1", "landed0"]);
    let groups = e.groups[..1].to_vec();
    e.set_groups(groups);
    assert_eq!(selected(&e), ["x1"]);
}

#[test]
fn going_to_the_curves_shows_what_is_selected_and_selecting_there_changes_nothing() {
    let mut e = editor();
    e.select_keys(["x1"]);
    e.set_mode(Mode::Curves);
    assert_eq!(e.curve_tracks().len(), 1);

    let mut e = editor();
    e.set_mode(Mode::Curves);
    let before = e.view().curves;
    assert_eq!(before.len(), 2);
    let (x, y) = point(&e, "x1");
    e.press(x, y, Button::Primary, PLAIN);
    e.release();
    assert_eq!(selected(&e), ["x1"]);
    assert_eq!(e.view().curves, before);
}
