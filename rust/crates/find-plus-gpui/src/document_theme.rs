//! Conservative theme adaptation for rendered digital document pages.

use gpui_kit::Rgba as ThemeColor;
use image::RgbaImage;

const LIGHT_NEUTRAL_LUMA: f32 = 0.82;
const NEUTRAL_CHROMA: f32 = 0.09;
const MIN_BORDER_LIGHT_RATIO: f32 = 0.52;
const MIN_PAGE_LIGHT_RATIO: f32 = 0.24;

/// Recolors neutral page pixels while preserving saturated images and marks.
pub fn adapt_document_page(
    image: &mut RgbaImage,
    background: ThemeColor,
    foreground: ThemeColor,
) -> bool {
    if !looks_like_digital_page(image) {
        return false;
    }
    let background_luma = luma(background.r, background.g, background.b);
    let foreground_luma = luma(foreground.r, foreground.g, foreground.b);
    for pixel in image.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        if alpha < 32 {
            continue;
        }
        let red = f32::from(red) / 255.0;
        let green = f32::from(green) / 255.0;
        let blue = f32::from(blue) / 255.0;
        if chroma(red, green, blue) > NEUTRAL_CHROMA {
            continue;
        }
        let original_luma = luma(red, green, blue);
        let target_luma =
            background_luma + (1.0 - original_luma) * (foreground_luma - background_luma);
        let delta = target_luma - original_luma;
        pixel.0[0] = to_u8(red + delta);
        pixel.0[1] = to_u8(green + delta);
        pixel.0[2] = to_u8(blue + delta);
    }
    true
}

fn looks_like_digital_page(image: &RgbaImage) -> bool {
    let (width, height) = image.dimensions();
    if width < 8 || height < 8 {
        return false;
    }
    let step = usize::try_from((width.max(height) / 160).max(1)).unwrap_or(1);
    let border_x = (width / 40).max(1);
    let border_y = (height / 40).max(1);
    let mut total = 0_u32;
    let mut light_neutral = 0_u32;
    let mut border_total = 0_u32;
    let mut border_light_neutral = 0_u32;
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let pixel = image.get_pixel(x, y);
            let [red, green, blue, alpha] = pixel.0;
            if alpha < 32 {
                continue;
            }
            let red = f32::from(red) / 255.0;
            let green = f32::from(green) / 255.0;
            let blue = f32::from(blue) / 255.0;
            let is_light_neutral = luma(red, green, blue) >= LIGHT_NEUTRAL_LUMA
                && chroma(red, green, blue) <= NEUTRAL_CHROMA;
            total = total.saturating_add(1);
            light_neutral = light_neutral.saturating_add(u32::from(is_light_neutral));
            if x < border_x
                || y < border_y
                || x >= width.saturating_sub(border_x)
                || y >= height.saturating_sub(border_y)
            {
                border_total = border_total.saturating_add(1);
                border_light_neutral =
                    border_light_neutral.saturating_add(u32::from(is_light_neutral));
            }
        }
    }
    ratio(light_neutral, total) >= MIN_PAGE_LIGHT_RATIO
        && ratio(border_light_neutral, border_total) >= MIN_BORDER_LIGHT_RATIO
}

fn ratio(numerator: u32, denominator: u32) -> f32 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f32 / denominator as f32
    }
}

fn luma(red: f32, green: f32, blue: f32) -> f32 {
    red.mul_add(0.2126, green.mul_add(0.7152, blue * 0.0722))
}

fn chroma(red: f32, green: f32, blue: f32) -> f32 {
    red.max(green).max(blue) - red.min(green).min(blue)
}

fn to_u8(channel: f32) -> u8 {
    let scaled = (channel.clamp(0.0, 1.0) * 255.0).round();
    u8::try_from(scaled as u32).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn dark_background() -> ThemeColor {
        ThemeColor {
            r: 31.0 / 255.0,
            g: 31.0 / 255.0,
            b: 31.0 / 255.0,
            a: 1.0,
        }
    }

    fn dark_foreground() -> ThemeColor {
        ThemeColor {
            r: 204.0 / 255.0,
            g: 204.0 / 255.0,
            b: 204.0 / 255.0,
            a: 1.0,
        }
    }

    #[test]
    fn white_page_background_and_black_text_follow_the_dark_theme() {
        let mut page = RgbaImage::from_pixel(80, 80, Rgba([255, 255, 255, 255]));
        for y in 30..50 {
            for x in 20..60 {
                page.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }

        assert!(adapt_document_page(
            &mut page,
            dark_background(),
            dark_foreground()
        ));

        assert!(page.get_pixel(2, 2).0[0] < 40);
        assert!(page.get_pixel(40, 40).0[0] > 190);
    }

    #[test]
    fn saturated_picture_pages_keep_their_colors() {
        let mut page = RgbaImage::from_fn(80, 80, |x, y| {
            Rgba([
                u8::try_from((x * 3) % 256).unwrap_or_default(),
                u8::try_from((y * 5) % 256).unwrap_or_default(),
                180,
                255,
            ])
        });
        let original = page.clone();

        assert!(!adapt_document_page(
            &mut page,
            dark_background(),
            dark_foreground()
        ));
        assert_eq!(page, original);
    }
}
