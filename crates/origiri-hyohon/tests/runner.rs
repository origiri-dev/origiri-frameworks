//! Runner behavior on toolkit-generic fixtures (no origiri widgets).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use origiri_hyohon::{
    EdgeCases, Findings, Frame, Hyohon, Interaction, Matrix, Observation, Size, observe,
};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Records `(frame key, width, height)` of every frame.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<(String, f32, f32)>>>);

impl Observation for Recorder {
    fn rule(&self) -> &'static str {
        "recorder"
    }

    fn observe(&self, frame: &Frame<'_>, _findings: &mut Findings<'_>) {
        self.0
            .lock()
            .unwrap()
            .push((frame.key.clone(), frame.size.width, frame.size.height));
    }
}

#[test]
fn discovers_variants_and_shows_natural_size() {
    let recorder = Recorder::default();
    let report = Hyohon::new(fixtures())
        .specimens("basic")
        .observe(recorder.clone())
        .run();
    report.assert_clean();
    assert_eq!(report.specimens, 2);
    let frames = recorder.0.lock().unwrap().clone();
    assert_eq!(
        frames,
        vec![
            ("SwatchSpecimen".to_string(), 120.0, 60.0),
            ("SwatchWide".to_string(), 220.0, 60.0),
        ],
        "variants are found via inheritance and shown at preferred size"
    );
}

#[test]
fn size_axis_overrides_width_and_labels_frames() {
    let recorder = Recorder::default();
    Hyohon::new(fixtures())
        .specimens("basic")
        .conditions(Matrix::new().axis(Size::natural_and([300.0])))
        .observe(recorder.clone())
        .run()
        .assert_clean();
    let keys: Vec<_> = recorder
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|f| (f.0.clone(), f.1))
        .collect();
    assert!(keys.contains(&("SwatchSpecimen".to_string(), 120.0)));
    assert!(keys.contains(&("SwatchSpecimen@w300".to_string(), 300.0)));
}

#[test]
fn overflow_is_reported_per_frame() {
    let report = Hyohon::new(fixtures())
        .specimens("overflow")
        .observe_all(observe::standard())
        .run();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let keys: Vec<_> = report
        .findings
        .iter()
        .map(|f| (f.rule.as_str(), f.key.as_str()))
        .collect();
    assert_eq!(keys, vec![("overflow", "OverflowSpecimen")]);
    assert!(
        report.findings[0]
            .message
            .contains("OverflowSpecimen::spill")
    );
}

#[test]
fn baseline_accepts_known_findings_and_reports_stale_entries() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hyohon-baseline-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("baseline");
    std::fs::write(
        &path,
        "# comment\n[overflow] OverflowSpecimen\n[overflow] Gone\n",
    )
    .unwrap();

    let report = Hyohon::new(fixtures())
        .specimens("overflow")
        .observe_all(observe::standard())
        .baseline(&path)
        .run();
    assert!(
        report.is_clean(),
        "{:?} {:?}",
        report.findings,
        report.errors
    );
    assert_eq!(report.baselined.len(), 1);
    assert_eq!(report.stale_baseline, vec!["[overflow] Gone".to_string()]);
}

#[test]
fn layout_neutral_compares_natural_sizes_across_edge_values() {
    let report = Hyohon::new(fixtures())
        .specimens("neutral")
        .edge_cases(EdgeCases::default())
        .observe(
            observe::LayoutNeutral::default()
                .arg("Badge", "badge")
                .arg("Badge", "label")
                .arg("Badge", "missing"),
        )
        .run();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let keys: Vec<_> = report.findings.iter().map(|f| f.key.as_str()).collect();
    // Empty and short labels may keep the size; long ones must not.
    assert!(keys.contains(&"BadgeSpecimen@label=long"), "{keys:?}");
    assert!(keys.contains(&"unmatched/Badge/missing"), "{keys:?}");
    assert!(!keys.iter().any(|k| k.contains("badge=")), "{keys:?}");
}

#[test]
fn press_reaches_reports_a_focus_scope_swallowing_the_press() {
    let report = Hyohon::new(fixtures())
        .specimens("press")
        .probes([Interaction::Pressed])
        .observe(observe::PressReaches::default())
        .run();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let keys: Vec<_> = report.findings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, vec!["SwallowSpecimen@pressed/SwallowSpecimen::touch"]);
}

#[test]
fn contained_reports_items_leaving_a_clipping_container() {
    let report = Hyohon::new(fixtures())
        .specimens("contained")
        .observe(
            observe::Contained::default()
                .within_padding(
                    "BarSpecimen::bar",
                    4.0,
                    4.0,
                    ["BarSpecimen::fits", "BarSpecimen::spills"],
                )
                .within("BarSpecimen::bar", ["Nothing"]),
        )
        .run();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let keys: Vec<_> = report.findings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "BarSpecimen/BarSpecimen::bar > BarSpecimen::spills",
            "unmatched/BarSpecimen::bar > Nothing",
        ]
    );
}

#[test]
fn edge_values_land_in_the_default_slot() {
    let report = Hyohon::new(fixtures())
        .specimens("edge")
        .filter("Label")
        .edge_cases(EdgeCases::default())
        .observe(observe::Overflow::default())
        .run();
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let keys: Vec<_> = report.findings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        vec!["LabelSpecimen@text=cjk", "LabelSpecimen@text=long"]
    );
}

#[test]
fn goldens_skip_edge_frames_and_filtered_runs_keep_unseen_goldens() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hyohon-golden-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("OtherSpecimen.png"), b"not really a png").unwrap();

    let report = Hyohon::new(fixtures())
        .specimens("edge")
        .filter("Label")
        .edge_cases(EdgeCases::default())
        .observe(observe::PixelGolden::new(&dir, &dir).update(true))
        .observe(observe::GeometryGolden::new(&dir).update(true))
        .run();
    report.assert_clean();

    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(
        files,
        vec![
            "LabelSpecimen.layout.txt",
            "LabelSpecimen.png",
            "OtherSpecimen.png"
        ],
        "edge frames are not snapshotted; unseen goldens survive a filtered update"
    );
}

fn finding_keys(report: &origiri_hyohon::Report, rule: &str) -> Vec<String> {
    report
        .findings
        .iter()
        .filter(|f| f.rule == rule)
        .map(|f| f.key.clone())
        .collect()
}

#[test]
fn accessibility_hit_targets_and_focus_visibility() {
    let recorder = Recorder::default();
    let report = Hyohon::new(fixtures())
        .specimens("a11y")
        .probes(Interaction::all())
        .observe_all(observe::standard())
        .observe(recorder.clone())
        .run();
    assert!(report.errors.is_empty(), "{:?}", report.errors);

    let a11y = finding_keys(&report, "accessibility");
    assert!(
        a11y.iter()
            .any(|k| k.starts_with("BareButtonSpecimen/BareButtonSpecimen::area")),
        "{a11y:?}"
    );
    assert!(
        a11y.iter()
            .any(|k| k.starts_with("SilentFocusSpecimen/") && k.ends_with("/no-label")),
        "{a11y:?}"
    );
    assert!(
        a11y.contains(&"BareButtonSpecimen/BareButtonSpecimen::area/no-keyboard".to_string()),
        "{a11y:?}"
    );
    assert!(
        !a11y.iter().any(|k| k.starts_with("GoodButtonSpecimen")),
        "{a11y:?}"
    );

    assert_eq!(
        finding_keys(&report, "hit-target"),
        vec!["BareButtonSpecimen/BareButtonSpecimen::area"]
    );
    let focus = finding_keys(&report, "focus-visible");
    assert!(
        focus.contains(&"SilentFocusSpecimen".to_string()),
        "{focus:?}"
    );
    assert!(
        !focus.contains(&"GoodButtonSpecimen".to_string()),
        "{focus:?}"
    );

    let keys: Vec<String> = recorder
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|f| f.0.clone())
        .collect();
    for expected in [
        "GoodButtonSpecimen@hover",
        "GoodButtonSpecimen@pressed",
        "GoodButtonSpecimen@focus",
    ] {
        assert!(keys.contains(&expected.to_string()), "{keys:?}");
    }
    assert!(
        !keys.contains(&"BareButtonSpecimen@focus".to_string()),
        "probes that do not apply are skipped: {keys:?}"
    );
}

#[test]
fn primary_layout_goldens_record_focus_order() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hyohon-focus-order-test");
    let _ = std::fs::remove_dir_all(&dir);
    Hyohon::new(fixtures())
        .specimens("a11y")
        .filter("GoodButton")
        .observe(observe::GeometryGolden::new(&dir).update(true))
        .run()
        .assert_clean();
    let text = std::fs::read_to_string(dir.join("GoodButtonSpecimen.layout.txt")).unwrap();
    assert!(
        text.contains("focus order: GoodButtonSpecimen::fs\n"),
        "{text}"
    );
    assert!(text.contains("role=Button label=\"OK\""), "{text}");
}

#[test]
fn tab_over_pointer_only_targets_focuses_nothing() {
    // Slint's Tab navigation leaves the last refused candidate (here the
    // TouchArea) in `focus_item`; it must not count as focused.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hyohon-no-focus-test");
    let _ = std::fs::remove_dir_all(&dir);
    Hyohon::new(fixtures())
        .specimens("a11y")
        .filter("BareButton")
        .observe(observe::GeometryGolden::new(&dir).update(true))
        .run()
        .assert_clean();
    let text = std::fs::read_to_string(dir.join("BareButtonSpecimen.layout.txt")).unwrap();
    assert!(!text.contains("focus"), "{text}");
}

#[test]
fn coverage_counts_open_popups_by_their_own_type() {
    let report = Hyohon::new(fixtures())
        .specimens("popup")
        .observe(observe::Coverage::new(["Hint"]))
        .run();
    assert!(
        report.is_clean(),
        "{:?} {:?}",
        report.findings,
        report.errors
    );
}

#[test]
fn pointer_only_affordances_are_exempt_from_role_and_keyboard_checks() {
    let report = Hyohon::new(fixtures())
        .specimens("a11y")
        .filter("BareButton")
        .observe(observe::Accessibility::default().pointer_only(["BareButtonSpecimen"]))
        .run();
    let a11y = finding_keys(&report, "accessibility");
    assert!(
        a11y.is_empty(),
        "a component-name entry covers its elements: {a11y:?}"
    );

    let report = Hyohon::new(fixtures())
        .specimens("a11y")
        .filter("BareButton")
        .observe(observe::Accessibility::default().pointer_only(["BareButton"]))
        .run();
    assert!(
        !finding_keys(&report, "accessibility").is_empty(),
        "entries match whole names, not prefixes"
    );
}

#[test]
fn elements_inside_popups_are_in_window_coordinates() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hyohon-popup-coords-test");
    let _ = std::fs::remove_dir_all(&dir);
    Hyohon::new(fixtures())
        .specimens("popup")
        .observe(observe::GeometryGolden::new(&dir).update(true))
        .run()
        .assert_clean();
    let text = std::fs::read_to_string(dir.join("PopupSpecimen.layout.txt")).unwrap();
    // The popup sits at (10, 10); its content used to be reported at (0, 0).
    assert!(
        text.contains("Rectangle#1 Rectangle (10, 10) 80x30"),
        "{text}"
    );
    assert!(text.contains("PopupSpecimen::hint Hint (10, 10)"), "{text}");
}

#[test]
fn centered_reports_off_centre_items_border_contact_and_unmatched_declarations() {
    let report = Hyohon::new(fixtures())
        .specimens("centered")
        .observe(
            observe::Centered::default()
                .within("Row", ["Row::centered"])
                .within_inset("Row", 1.0, ["Row::top"])
                .within("Row", ["Missing"]),
        )
        .run();
    let messages: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "centered")
        .map(|f| (f.key.clone(), f.message.clone()))
        .collect();
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert_eq!(messages[0].0, "RowSpecimen/Row#1 > Row::top");
    assert!(
        messages[0]
            .1
            .contains("not vertically centered (top gap 0, bottom gap 20)")
            && messages[0].1.contains("within the 1px border"),
        "{}",
        messages[0].1
    );
    assert_eq!(messages[1].0, "unmatched/Row > Missing");
}

#[test]
fn symmetric_padding_reports_asymmetry_skips_clipped_and_reports_unmatched() {
    let report = Hyohon::new(fixtures())
        .specimens("symmetric_padding")
        .observe(
            observe::SymmetricPadding::default()
                .vertical("GoodList", ["GoodList::item"])
                .vertical("AsymmetricList", ["AsymmetricList::item"])
                .vertical("ClippedList", ["ClippedList::item"])
                .vertical("GoodList", ["Missing"]),
        )
        .run();
    let messages: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule == "symmetric-padding")
        .map(|f| (f.key.clone(), f.message.clone()))
        .collect();
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert_eq!(messages[0].0, "ListSpecimen/AsymmetricList#1");
    assert!(
        messages[0]
            .1
            .contains("vertical padding is asymmetric (top gap 4, bottom gap 12)"),
        "{}",
        messages[0].1
    );
    assert_eq!(messages[1].0, "unmatched/GoodList > Missing");
}
