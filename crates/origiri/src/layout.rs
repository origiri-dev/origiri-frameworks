//! Layout helpers for Slint collection views.

/// One packed row in a [`JustifiedView`](../ui/widgets/justified_view.slint).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JustifiedRowLayout {
    pub start_index: usize,
    pub count: usize,
    pub height: f32,
}

/// Packs items with the given `aspect_ratios` (`width / height`) into rows that
/// fill `available_width` without distorting aspect ratios.
///
/// The final incomplete row stays at `target_row_height` instead of stretching
/// across the full width.
pub fn pack_justified_rows(
    aspect_ratios: &[f32],
    available_width: f32,
    target_row_height: f32,
    gap: f32,
) -> Vec<JustifiedRowLayout> {
    if aspect_ratios.is_empty() || available_width <= 1.0 || target_row_height <= 1.0 {
        return Vec::new();
    }

    let mut rows = Vec::new();
    let mut start_index = 0usize;
    let mut sum_ar = 0.0f32;
    let mut count = 0usize;

    for (i, &raw_ar) in aspect_ratios.iter().enumerate() {
        let ar = if raw_ar.is_finite() && raw_ar > 0.05 {
            raw_ar.clamp(0.1, 10.0)
        } else {
            1.0
        };
        sum_ar += ar;
        count += 1;

        let gaps = (count.saturating_sub(1) as f32) * gap;
        let row_w = sum_ar * target_row_height + gaps;
        if row_w >= available_width {
            let usable_w = (available_width - gaps).max(32.0);
            let height = (usable_w / sum_ar).max(32.0);
            rows.push(JustifiedRowLayout {
                start_index,
                count,
                height,
            });
            start_index = i + 1;
            sum_ar = 0.0;
            count = 0;
        }
    }

    if count > 0 {
        rows.push(JustifiedRowLayout {
            start_index,
            count,
            height: target_row_height,
        });
    }

    rows
}

/// One placed item in a [`MasonryView`](../ui/widgets/masonry_view.slint).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasonryItemLayout {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Full masonry layout result, from which visible windows are sliced on scroll.
#[derive(Debug, Clone, Default)]
pub struct MasonryLayout {
    pub items: Vec<MasonryItemLayout>,
    pub total_height: f32,
}

impl MasonryLayout {
    /// Returns only items intersecting `[view_top - buffer, view_top + view_height + buffer]`.
    pub fn visible_window(
        &self,
        view_top: f32,
        view_height: f32,
        buffer: f32,
    ) -> Vec<MasonryItemLayout> {
        let min_y = (view_top - buffer).max(0.0);
        let max_y = view_top + view_height.max(1.0) + buffer;
        self.items
            .iter()
            .copied()
            .filter(|item| item.y + item.height >= min_y && item.y <= max_y)
            .collect()
    }
}

/// Packs items with `aspect_ratios` (`width / height`) into columns using
/// shortest-column-first placement.
pub fn pack_masonry_items(
    aspect_ratios: &[f32],
    available_width: f32,
    target_col_width: f32,
    gap: f32,
    show_labels: bool,
    label_height: f32,
) -> MasonryLayout {
    if aspect_ratios.is_empty() || available_width <= 1.0 || target_col_width <= 1.0 {
        return MasonryLayout::default();
    }

    let cols = ((available_width + gap) / (target_col_width + gap))
        .floor()
        .max(1.0) as usize;
    let col_w = ((available_width - (cols.saturating_sub(1) as f32) * gap) / cols as f32)
        .floor()
        .max(32.0);
    let extra_h = if show_labels { label_height } else { 0.0 };

    let mut col_heights = vec![0.0f32; cols];
    let mut items = Vec::with_capacity(aspect_ratios.len());

    for (index, &raw_ar) in aspect_ratios.iter().enumerate() {
        let (col, _) = col_heights
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap_or((0, &0.0));

        let ar = if raw_ar.is_finite() && raw_ar > 0.05 {
            raw_ar.clamp(0.1, 10.0)
        } else {
            1.0
        };
        let height = (col_w / ar).round().max(32.0) + extra_h;
        let x = col as f32 * (col_w + gap);
        let y = col_heights[col];

        items.push(MasonryItemLayout {
            index,
            x,
            y,
            width: col_w,
            height,
        });
        col_heights[col] = y + height + gap;
    }

    let total_height = col_heights
        .into_iter()
        .fold(0.0f32, f32::max)
        .sub_clamp_gap(gap);

    MasonryLayout {
        items,
        total_height,
    }
}

trait SubClampGap {
    fn sub_clamp_gap(self, gap: f32) -> f32;
}

impl SubClampGap for f32 {
    fn sub_clamp_gap(self, gap: f32) -> f32 {
        if self > gap { self - gap } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_rows_to_fill_width_and_keeps_tail_at_target_height() {
        let ars = [1.5, 1.5, 1.5, 1.0];
        let rows = pack_justified_rows(&ars, 400.0, 140.0, 6.0);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].start_index, 0);
        assert_eq!(rows[0].count, 2);
        assert!((rows[0].height * 3.0 + 6.0 - 400.0).abs() < 0.1);
        assert_eq!(rows[1].start_index, 2);
        assert_eq!(rows[1].count, 2);
        assert_eq!(rows[1].height, 140.0);
    }

    #[test]
    fn packs_masonry_shortest_column_first_and_slices_window() {
        let ars = [0.5, 1.0, 2.0, 1.0];
        let layout = pack_masonry_items(&ars, 310.0, 150.0, 10.0, false, 22.0);
        assert_eq!(layout.items.len(), 4);
        // Col 0 gets index 0 (tall, h=300), Col 1 gets index 1 (h=150) & index 2 (h=75, y=160)
        // then index 3 (y=245 in Col 1 since 245 < 310).
        assert_eq!(layout.items[0].x, 0.0);
        assert_eq!(layout.items[1].x, 160.0);
        assert_eq!(layout.items[2].x, 160.0);
        assert_eq!(layout.items[3].x, 160.0);
        assert!(layout.total_height > 300.0);

        let win = layout.visible_window(0.0, 160.0, 0.0);
        assert!(win.iter().any(|it| it.index == 0));
        assert!(win.iter().any(|it| it.index == 1));
    }
}
