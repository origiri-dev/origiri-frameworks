# Layer placement review (started 2026-12-12)

Goal: put every origiri part (crates/origiri/ui) in the layer its role
belongs to. Layers (barrel comment in crates/origiri/ui/widgets.slint):
tokens < {paint, behavior} < assembly < widgets < {templates, views}.
paint = draws state, no input, no meaning of its own (no accessible-*);
behavior = input -> state, draws nothing; assembly = paint + behavior +
ring + a11y role; widgets = parts with a responsibility; templates =
compositions of widgets.

## Process (author, 2026-12-12)
- Judge each part ONE AT A TIME with the author; present my own judgment
  and reason, wait for the decision.
- Keep the decided changes uncommitted; propose ONE commit at the end.
- Push only when told. No trailers. Commit with
  `jj split --no-pager -m "..." '~(tmtroot | .agents)'`.

## Done
- [x] Committed unnslvxn (not pushed; main/origin at qrvylzul 84598bf3):
      ConfirmDialog, PromptDialog, ViewTypePicker -> templates/;
      Separator, VerticalSeparator -> paint/; ToolBarSeparator stays in
      widgets (places a short VerticalSeparator in a tool bar). No golden
      changed.

## Open decision 1 (asked, NO answer yet): may a widget contain a widget?
Fact: the layer lint (origiri-gallery/tests/lint.rs `LayerImports`) only
forbids imports between the directories of one layer (paint <-> behavior,
templates <-> views); widgets importing widgets is allowed today.
My proposal: split by the number of roles the user deals with, not by
imports.
- widget: one role for the user; an inner widget that only serves that
  role keeps it a widget (SearchField's clear button serves "enter a
  search" -> SearchField stays a widget).
- template: several roles laid out into one scene (ConfirmDialog: a
  message + buttons to choose -> template; the three moved parts also
  fit this).
Alternative (rejected by me): "imports a widget => template" is
mechanical but makes a field with a clear button a "scene".

## Candidates, to judge one by one after decision 1
Widgets importing widgets (relative imports, missed by the first survey):
- IconButton inside: BottomPanel, CollapsiblePanel, IoErrorBanner,
  SearchField, ToastNotification
- ThemedMenu / MenuButton inside: MenuButton, SideTitleBar, PaneManager
- several widgets: PaneHost (Bar, MenuBar, IconButton), Section (Badge,
  ToggleSwitch), FloatingWindow (ResizeEdges, IconButton)
- one widget: CollapsibleTextField (TextField), Notifications
  (ToastNotification), FileGrid (RubberBandArea); MenuBar uses the
  MenuState global (not a widget; likely fine)
- DetailToggleButton imports Badge.
Input-free widgets (no TouchArea/FocusScope/behavior/callback):
- frames / skeletons: Bar (+BarStart/Center/End), ToolBar, StatusBar,
  PropertyRow / PropertySection, BottomPanel, CollapsiblePanel. My view
  so far: stay widgets (they have a role in an app's layout; a new layer
  would add a distinction, not clarity) -- still to confirm per part.
- marks: Badge / CornerBadge, IconStack (meaning? judge each), SectionLabel
  (an app-placed heading -> widget; TabLabel is paint because it only
  draws a tab's content -- consistent), ToolTip, ToastNotification,
  ProgressBar.
Defect found: ProgressBar has no accessible-role (should be
progress-indicator) -- fix in this task.

## Notes
- Other task file .agents/tasks/pane-host-parity.md is not this task's.
- Moving a file: fix relative imports (`"x.slint"`) to `@origiri/<layer>/`,
  specimens, origiri-gallery/tests/fixtures, barrel sections; run
  `timeout 590 cargo test --workspace --all-targets --no-fail-fast --offline`.
