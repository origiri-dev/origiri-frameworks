//! Shared image aspect ratio height calculator for canvas nodes/cards.

/// Calculates total node/card height from title width, original image dimensions, header height, and margin Y.
pub fn calc_image_card_height(
    width: f32,
    orig_w: u32,
    orig_h: u32,
    header_h: f32,
    margin_y: f32,
) -> f32 {
    let content_w = width.max(10.0);
    let image_h = if orig_w > 0 {
        content_w * (orig_h as f32) / (orig_w as f32)
    } else {
        120.0
    };
    header_h + image_h + margin_y * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_keeps_the_images_aspect_ratio_plus_header_and_margins() {
        // 200 wide, a 400x100 image => 50 tall; + 28 header + 2 * 6 margin.
        assert_eq!(
            calc_image_card_height(200.0, 400, 100, 28.0, 6.0),
            28.0 + 50.0 + 12.0
        );
    }

    #[test]
    fn an_unknown_image_size_gets_a_120px_placeholder() {
        assert_eq!(
            calc_image_card_height(200.0, 0, 0, 28.0, 6.0),
            28.0 + 120.0 + 12.0
        );
    }

    #[test]
    fn a_tiny_width_is_floored_so_the_height_stays_sane() {
        assert_eq!(calc_image_card_height(1.0, 100, 100, 0.0, 0.0), 10.0);
    }
}
