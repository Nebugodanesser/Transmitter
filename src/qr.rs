use gtk::prelude::*;

use qrcode::{Color, QrCode};

/// A compact, drawable QR matrix. The quiet zone is added while drawing, so
/// the same matrix can be used at any size.
#[derive(Clone)]
pub struct QrMatrix {
    width: usize,
    modules: Vec<bool>,
}

impl QrMatrix {
    pub fn new(text: &str) -> qrcode::QrResult<Self> {
        let code = QrCode::new(text.as_bytes())?;
        let width = code.width();
        let modules = code
            .to_colors()
            .into_iter()
            .map(|color| color == Color::Dark)
            .collect();
        Ok(Self { width, modules })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.modules
            .get(y * self.width + x)
            .copied()
            .unwrap_or(false)
    }
}

/// Draws a high-contrast black-on-white QR code with a four-module quiet zone.
/// The code is always dark-on-light, even in the dark theme, because phone
/// cameras need that contrast.
pub fn draw(context: &cairo::Context, width: f64, height: f64, matrix: &QrMatrix) {
    context.set_source_rgb(1.0, 1.0, 1.0);
    context.rectangle(0.0, 0.0, width, height);
    let _ = context.fill();

    let side = width.min(height);
    let modules = matrix.width();
    if side <= 0.0 || modules == 0 {
        return;
    }

    let modules_with_quiet_zone = modules + 8;
    let mut module = (side / modules_with_quiet_zone as f64).floor();
    if module < 1.0 {
        module = side / modules_with_quiet_zone as f64;
    }
    let total = module * modules_with_quiet_zone as f64;
    let offset_x = ((width - total) / 2.0).floor();
    let offset_y = ((height - total) / 2.0).floor();
    let start_x = offset_x + module * 4.0;
    let start_y = offset_y + module * 4.0;

    context.set_antialias(cairo::Antialias::None);
    context.set_source_rgb(0.0, 0.0, 0.0);
    for y in 0..modules {
        for x in 0..modules {
            if matrix.is_dark(x, y) {
                context.rectangle(
                    start_x + x as f64 * module,
                    start_y + y as f64 * module,
                    module,
                    module,
                );
            }
        }
    }
    let _ = context.fill();
    context.set_antialias(cairo::Antialias::Default);
}

pub fn drawing_area(matrix: QrMatrix, size: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(size);
    area.set_content_height(size);
    area.set_size_request(size, size);
    area.add_css_class("qr-canvas");
    area.set_draw_func(move |_, context, width, height| {
        draw(context, width as f64, height as f64, &matrix);
    });
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_has_a_usable_size() {
        let matrix = QrMatrix::new("http://192.168.1.10:34567/t/abc123/").unwrap();
        assert!(matrix.width() >= 21);
        assert!(matrix.width() % 4 == 1);
        let dark = (0..matrix.width())
            .flat_map(|y| (0..matrix.width()).map(move |x| (x, y)))
            .filter(|(x, y)| matrix.is_dark(*x, *y))
            .count();
        assert!(dark > 0);
        assert!(dark < matrix.width() * matrix.width());
    }

    #[test]
    fn too_much_data_is_rejected() {
        let text = "x".repeat(10_000);
        assert!(QrMatrix::new(&text).is_err());
    }
}
