use rust_glass::prelude::*;
pub const TEXT: Color = Color::hex(0xe8f1ff);
pub const TEXT_MUTED: Color = Color::hex(0xb4cbea);
pub const BLUE_SOFT: Color = Color::hex(0x9bc9ff);
pub const JADE_LIGHT: Color = Color::hex(0x5fe0b8);
pub const WARN: Color = Color::hex(0xf2b84b);
pub const PAGES: [(Icon, &str); 6] = [
    (Icon::Grid, "Dashboard"),
    (Icon::Play, "Games"),
    (Icon::Sliders, "Profiles"),
    (Icon::Forward, "Benchmark"),
    (Icon::Calendar, "Journal"),
    (Icon::Gear, "Settings"),
];

pub fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    ui.glass_panel(Material::REGULAR, body);
}
pub fn label(ui: &mut Ui, text: impl AsRef<str>, size: f32, color: Color) {
    ui.styled_text(text.as_ref(), TextStyle::new(size), color);
}
pub fn primary(ui: &mut Ui, t: &str) -> bool {
    ui.prominent_button(t).clicked()
}
pub fn confirm(title: &str, body: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(body)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

pub fn backdrop(ctx: &mut Context) {
    let r = ctx.screen;
    let mut p = ctx.background();
    p.gradient(
        r.expand(64.),
        0.,
        Color::hex(0x07111f),
        Color::hex(0x12305a),
        vec2(0.6, 0.8),
    );
    for (x, y, radius, color) in [
        (0.05, 0.07, 0.34, 0x2f7bff),
        (1.03, 0.79, 0.48, 0x00a67e),
        (0.71, 0.94, 0.35, 0x215db0),
    ] {
        let d = r.height() * radius;
        let area =
            Rect::from_center_size(vec2(x * r.width(), y * r.height()), vec2(2. * d, 2. * d));
        p.gradient(
            area,
            d,
            Color::hex(color),
            Color::hex(0x07111f).fade(0.1),
            vec2(0.5, 0.9),
        );
    }
}

#[test]
fn glass_text_meets_aa() {
    const BG_DEEP: Color = Color::hex(0x07111f);
    const SURFACE_DARK_BLUE: Color = Color::hex(0x12305a);
    const DANGER: Color = Color::hex(0xffa4a4);
    fn luminance(c: Color) -> f64 {
        let linear = |byte: f32| {
            let x = f64::from(byte);
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }
    let check = |light, dark| {
        let ratio = (luminance(light) + 0.05) / (luminance(dark) + 0.05);
        assert!(ratio >= 4.5, "{light:?} on {dark:?}: {ratio:.2}");
    };
    // Bright blue rail, jade card and selected tab sampled at 1140 x 780.
    for background in [
        Color::hex(0x2c4878),
        Color::hex(0x1a4d4b),
        SURFACE_DARK_BLUE,
    ] {
        for text in [TEXT, TEXT_MUTED, BLUE_SOFT, JADE_LIGHT, WARN, DANGER] {
            check(text, background);
        }
    }
    check(TEXT, Color::hex(0x344d74));
    check(BLUE_SOFT, BG_DEEP);
}
