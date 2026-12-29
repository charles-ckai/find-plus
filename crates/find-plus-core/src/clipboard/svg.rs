use std::fmt::Write as _;

use crate::clipboard::{
    ClipboardPaint, ClipboardShape, ClipboardTextAlignment, ClipboardTextBody, ClipboardTextRun,
};
use crate::table::RgbaColor;

pub(super) fn render_document(shapes: &[ClipboardShape]) -> String {
    let (min_x, min_y, width, height) = bounds(shapes);
    let mut writer = SvgWriter::default();
    let mut body = String::new();
    for shape in shapes {
        writer.render_shape(&mut body, shape);
    }

    let mut output = String::with_capacity(writer.defs.len() + body.len() + 256);
    let _ = write!(
        output,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.2}\" height=\"{height:.2}\" \
         viewBox=\"{min_x:.2} {min_y:.2} {width:.2} {height:.2}\">"
    );
    if !writer.defs.is_empty() {
        output.push_str("<defs>");
        output.push_str(&writer.defs);
        output.push_str("</defs>");
    }
    output.push_str(&body);
    output.push_str("</svg>");
    output
}

#[derive(Debug, Default)]
struct SvgWriter {
    defs: String,
    next_gradient: usize,
}

impl SvgWriter {
    fn render_shape(&mut self, output: &mut String, shape: &ClipboardShape) {
        let width = shape.width().max(1.0);
        let height = shape.height().max(1.0);
        let fill = self.paint_attribute(shape.fill_paint());
        let stroke = shape.stroke_style();
        let (stroke_hex, stroke_opacity) = stroke
            .map(|stroke| color_with_opacity(stroke.color()))
            .unwrap_or_else(|| ("none".to_owned(), None));

        let transform = shape_transform(shape, width, height);
        let _ = write!(output, "<g transform=\"{transform}\">");
        if let Some(name) = shape.name_value() {
            let _ = write!(output, "<title>{}</title>", escape_xml(name));
        }

        let path = if shape.path().trim().is_empty() {
            format!("M0 0 H{width} V{height} H0 Z")
        } else {
            shape.path().to_owned()
        };
        let _ = write!(output, "<path d=\"{}\"", escape_xml_attr(&path));
        match fill {
            Some((paint, opacity)) => {
                let _ = write!(output, " fill=\"{paint}\"");
                if let Some(opacity) = opacity {
                    let _ = write!(output, " fill-opacity=\"{opacity:.3}\"");
                }
            }
            None => output.push_str(" fill=\"none\""),
        }
        if let Some(stroke) = stroke {
            let _ = write!(
                output,
                " stroke=\"{stroke_hex}\" stroke-width=\"{:.3}\"",
                stroke.width()
            );
            if let Some(opacity) = stroke_opacity {
                let _ = write!(output, " stroke-opacity=\"{opacity:.3}\"");
            }
            if stroke.is_dashed() {
                output.push_str(" stroke-dasharray=\"6 4\"");
            }
        }
        output.push_str("/>");

        if let Some(text) = shape.text_body() {
            render_text(output, text, width, height);
        }
        output.push_str("</g>");
    }

    fn paint_attribute(&mut self, paint: Option<&ClipboardPaint>) -> Option<(String, Option<f32>)> {
        match paint? {
            ClipboardPaint::Solid(color) => {
                if color.alpha() == 0 {
                    None
                } else {
                    Some(color_with_opacity(*color))
                }
            }
            ClipboardPaint::LinearGradient { angle_deg, stops } => {
                if stops.is_empty() {
                    return None;
                }
                let id = self.next_gradient;
                self.next_gradient += 1;
                let (x1, y1, x2, y2) = gradient_vector(*angle_deg);
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"g{id}\" x1=\"{x1:.3}\" y1=\"{y1:.3}\" x2=\"{x2:.3}\" y2=\"{y2:.3}\">"
                );
                for stop in stops {
                    let (color, opacity) = color_with_opacity(stop.color());
                    let _ = write!(
                        self.defs,
                        "<stop offset=\"{:.3}\" stop-color=\"{color}\"",
                        stop.position()
                    );
                    if let Some(opacity) = opacity {
                        let _ = write!(self.defs, " stop-opacity=\"{opacity:.3}\"");
                    }
                    self.defs.push_str("/>");
                }
                self.defs.push_str("</linearGradient>");
                Some((format!("url(#g{id})"), None))
            }
        }
    }
}

fn render_text(output: &mut String, body: &ClipboardTextBody, width: f32, height: f32) {
    let paragraphs = body.paragraphs();
    if paragraphs.is_empty() {
        return;
    }
    let max_font = paragraphs
        .iter()
        .flat_map(|paragraph| paragraph.runs())
        .filter_map(ClipboardTextRun::font_size_pt)
        .fold(14.0_f32, f32::max);
    let line_height = max_font * 1.25;
    let total_height = line_height * paragraphs.len() as f32;
    let mut y = (height - total_height) / 2.0 + max_font;
    y = y.max(max_font * 0.8);

    for paragraph in paragraphs {
        let (x, anchor) = match paragraph.horizontal_alignment() {
            ClipboardTextAlignment::Left | ClipboardTextAlignment::Justify => {
                (width * 0.06, "start")
            }
            ClipboardTextAlignment::Center => (width / 2.0, "middle"),
            ClipboardTextAlignment::Right => (width * 0.94, "end"),
        };
        let _ = write!(
            output,
            "<text x=\"{x:.2}\" y=\"{y:.2}\" text-anchor=\"{anchor}\" xml:space=\"preserve\">"
        );
        for run in paragraph.runs() {
            let mut style = String::new();
            if let Some(family) = run.font_family() {
                let _ = write!(style, "font-family:{};", css_font_family(family));
            }
            let size = run.font_size_pt().unwrap_or(max_font);
            let _ = write!(style, "font-size:{size:.2}px;");
            if let Some((color, opacity)) = run.text_color().map(color_with_opacity) {
                let _ = write!(style, "fill:{color};");
                if let Some(opacity) = opacity {
                    let _ = write!(style, "fill-opacity:{opacity:.3};");
                }
            }
            if run.is_bold() {
                style.push_str("font-weight:bold;");
            }
            if run.is_italic() {
                style.push_str("font-style:italic;");
            }
            let mut decorations = Vec::new();
            if run.is_underlined() {
                decorations.push("underline");
            }
            if run.is_struck_through() {
                decorations.push("line-through");
            }
            if !decorations.is_empty() {
                let _ = write!(style, "text-decoration:{};", decorations.join(" "));
            }
            if !style.is_empty() {
                let _ = write!(output, "<tspan style=\"{}\">", escape_xml_attr(&style));
            }
            output.push_str(&escape_xml(run.text()));
            if !style.is_empty() {
                output.push_str("</tspan>");
            }
        }
        output.push_str("</text>");
        y += line_height;
    }
}

fn shape_transform(shape: &ClipboardShape, width: f32, height: f32) -> String {
    let translate = format!(
        "{} {}",
        number(shape.x() + width / 2.0),
        number(shape.y() + height / 2.0)
    );
    let scale_x = if shape.is_flipped_horizontally() {
        -1.0
    } else {
        1.0
    };
    let scale_y = if shape.is_flipped_vertically() {
        -1.0
    } else {
        1.0
    };
    let scale = format!("{} {}", number(scale_x), number(scale_y));
    if shape.rotation().abs() < 0.001 && scale_x > 0.0 && scale_y > 0.0 {
        format!("translate({} {})", number(shape.x()), number(shape.y()))
    } else {
        format!(
            "translate({translate}) rotate({}) scale({scale}) translate({} {})",
            number(shape.rotation()),
            number(-width / 2.0),
            number(-height / 2.0)
        )
    }
}

fn bounds(shapes: &[ClipboardShape]) -> (f32, f32, f32, f32) {
    let Some(first) = shapes.first() else {
        return (0.0, 0.0, 1.0, 1.0);
    };
    let mut min_x = first.x();
    let mut min_y = first.y();
    let mut max_x = first.x() + first.width();
    let mut max_y = first.y() + first.height();
    for shape in shapes.iter().skip(1) {
        min_x = min_x.min(shape.x());
        min_y = min_y.min(shape.y());
        max_x = max_x.max(shape.x() + shape.width());
        max_y = max_y.max(shape.y() + shape.height());
    }
    (
        min_x,
        min_y,
        (max_x - min_x).max(1.0),
        (max_y - min_y).max(1.0),
    )
}

fn gradient_vector(angle_deg: Option<f32>) -> (f32, f32, f32, f32) {
    let angle = angle_deg.unwrap_or(0.0).to_radians();
    let dx = angle.sin();
    let dy = -angle.cos();
    (
        0.5 - dx * 0.5,
        0.5 - dy * 0.5,
        0.5 + dx * 0.5,
        0.5 + dy * 0.5,
    )
}

fn color_with_opacity(color: RgbaColor) -> (String, Option<f32>) {
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        color.red(),
        color.green(),
        color.blue()
    );
    let opacity = (color.alpha() < 255)
        .then(|| f32::from(color.alpha()) / 255.0)
        .filter(|opacity| *opacity > 0.0);
    (hex, opacity)
}

fn css_font_family(family: &str) -> String {
    if family.contains('\'') {
        format!("\"{}\",sans-serif", family.replace('"', "\\\""))
    } else {
        format!("'{family}',sans-serif")
    }
}

fn number(value: f32) -> String {
    if !value.is_finite() {
        "0".to_owned()
    } else {
        format!("{value:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn escape_xml(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(character),
        }
    }
    output
}

fn escape_xml_attr(value: &str) -> String {
    escape_html_attr(value)
}

fn escape_html_attr(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{
        ClipboardGradientStop, ClipboardShape, ClipboardStroke, ClipboardTextParagraph,
        ClipboardTextRun,
    };

    #[test]
    fn svg_shape_preserves_vector_path_gradient_stroke_and_editable_text() {
        let body = ClipboardTextBody::new([ClipboardTextParagraph::new([ClipboardTextRun::new(
            "Editable",
        )
        .with_font_family("Calibri")
        .with_font_size_pt(18.0)
        .bold()
        .color(RgbaColor::rgb(255, 255, 255))])
        .alignment(ClipboardTextAlignment::Center)]);
        let shape = ClipboardShape::new(10.0, 20.0, 180.0, 90.0, "M0 0 H180 V90 H0 Z")
            .name("Hero shape")
            .fill(ClipboardPaint::LinearGradient {
                angle_deg: Some(90.0),
                stops: vec![
                    ClipboardGradientStop::new(0.0, RgbaColor::rgb(31, 78, 120)),
                    ClipboardGradientStop::new(1.0, RgbaColor::rgb(68, 114, 196)),
                ],
            })
            .stroke(ClipboardStroke::new(RgbaColor::rgb(0, 0, 0), 2.0).dashed())
            .text(body);

        let svg = render_document(&[shape]);
        assert!(svg.contains("<svg"));
        assert!(svg.contains("<linearGradient"));
        assert!(svg.contains("stroke-dasharray"));
        assert!(svg.contains("<path d=\"M0 0 H180 V90 H0 Z\""));
        assert!(svg.contains("<title>Hero shape</title>"));
        assert!(svg.contains("font-weight:bold;"));
        assert!(svg.contains("Editable"));
    }

    #[test]
    fn multiple_shapes_share_a_tight_view_box() {
        let first = ClipboardShape::new(10.0, 10.0, 20.0, 20.0, "M0 0 H20 V20 H0 Z");
        let second = ClipboardShape::new(50.0, 70.0, 30.0, 10.0, "M0 0 H30 V10 H0 Z");
        let svg = render_document(&[first, second]);
        assert!(svg.contains("viewBox=\"10.00 10.00 70.00 70.00\""));
    }
}
