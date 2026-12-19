//! Helpers for handing decoded RGBA images to GPUI.

use std::sync::Arc;

use gpui_kit::RenderImage;

/// Builds a GPUI render image from an RGBA image.
///
/// GPUI's `RenderImage` consumes BGRA bytes. Decoded files and FFmpeg frames
/// arrive as RGBA, so the red and blue channels are swapped exactly once here.
pub(crate) fn from_rgba(mut image: image::RgbaImage) -> Arc<RenderImage> {
    let bytes: &mut [u8] = &mut image;
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new([image::Frame::new(image)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_pixels_are_swapped_to_gpui_bgra() {
        // Arrange
        let image = image::RgbaImage::from_raw(2, 1, vec![255, 10, 20, 255, 30, 40, 250, 128])
            .expect("two RGBA pixels");

        // Act
        let rendered = from_rgba(image);

        // Assert
        assert_eq!(
            rendered.as_bytes(0),
            Some(&[20, 10, 255, 255, 250, 40, 30, 128][..])
        );
    }
}
