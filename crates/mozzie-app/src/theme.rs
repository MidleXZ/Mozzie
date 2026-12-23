use eframe::egui::*;
pub const BG_DEEP: Color32 = Color32::from_rgb(7, 17, 31);
pub const BG_NAVY: Color32 = Color32::from_rgb(11, 27, 51);
pub const SURFACE_DARK_BLUE: Color32 = Color32::from_rgb(18, 48, 90);
pub const BLUE: Color32 = Color32::from_rgb(47, 123, 255);
pub const BLUE_SOFT: Color32 = Color32::from_rgb(155, 201, 255);
pub const JADE: Color32 = Color32::from_rgb(0, 166, 126);
pub const JADE_LIGHT: Color32 = Color32::from_rgb(95, 224, 184);
pub const TEXT: Color32 = Color32::from_rgb(232, 241, 255);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(191, 211, 235);
pub const WARN: Color32 = Color32::from_rgb(242, 184, 75);
pub const DANGER: Color32 = Color32::from_rgb(255, 164, 164);
pub const BORDER: Color32 = Color32::from_rgb(30, 63, 107);
pub const PAGES: [&str; 6] = [
    "Dashboard",
    "Games",
    "Boost profile",
    "Benchmark",
    "Journal",
    "Settings",
];

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    if let Some(root) = std::env::var_os("WINDIR") {
        for name in ["SegUIVar.ttf", "segoeui.ttf"] {
            if let Ok(bytes) =
                std::fs::read(std::path::PathBuf::from(&root).join("Fonts").join(name))
            {
                fonts
                    .font_data
                    .insert("Segoe".into(), FontData::from_owned(bytes).into());
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, "Segoe".into());
                break;
            }
        }
    }
    let mut headings = fonts.families[&FontFamily::Proportional].clone();
    if let Some(bytes) = std::env::var_os("WINDIR").and_then(|root| {
        std::fs::read(std::path::PathBuf::from(root).join("Fonts/seguisb.ttf")).ok()
    }) {
        fonts
            .font_data
            .insert("Segoe Semibold".into(), FontData::from_owned(bytes).into());
        headings.insert(0, "Segoe Semibold".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), headings);
    ctx.set_fonts(fonts);
    ctx.global_style_mut(|s| {
        s.visuals = Visuals::dark();
        s.animation_time = 0.18;
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(16., 8.);
        s.spacing.interact_size.y = 36.;
        for key in [TextStyle::Body, TextStyle::Button] {
            s.text_styles.insert(key, FontId::proportional(16.));
        }
        let v = &mut s.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG_DEEP;
        v.weak_text_color = Some(TEXT_MUTED);
        v.disabled_alpha = 0.82;
        v.window_fill = BG_NAVY;
        v.extreme_bg_color = BG_DEEP;
        v.selection.bg_fill = SURFACE_DARK_BLUE;
        v.selection.stroke = Stroke::new(2., BLUE_SOFT);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = 14.into();
            w.bg_fill = SURFACE_DARK_BLUE;
            w.weak_bg_fill = SURFACE_DARK_BLUE;
            w.fg_stroke = Stroke::new(1.5, TEXT);
            w.bg_stroke = Stroke::new(1., BORDER);
            w.expansion = 0.;
        }
        v.widgets.hovered.bg_stroke = Stroke::new(2., BLUE_SOFT);
        v.widgets.active.bg_stroke = Stroke::new(2., JADE_LIGHT);
    });
}
// Cache both alpha masks once per egui context. The same soft circle can be
// tinted and scaled without an off-screen render pass or a blur shader.
fn mask(
    ctx: &Context,
    name: &'static str,
    size: [usize; 2],
    alpha: impl Fn(f32, f32) -> u8,
) -> TextureId {
    let key = Id::unique(name);
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return texture.id();
    }
    let [w, h] = size;
    let mut image = ColorImage::filled(size, Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            image[(x, y)] = Color32::from_white_alpha(alpha(
                x as f32 / (w - 1) as f32,
                y as f32 / (h - 1) as f32,
            ));
        }
    }
    let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
    let id = texture.id();
    ctx.data_mut(|d| d.insert_temp(key, texture));
    id
}

pub fn backdrop(ui: &Ui) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.rect_filled(rect, 0., BG_DEEP);
    let glow = mask(ui.ctx(), "mozzie-glow", [192, 192], |x, y| {
        let distance = (vec2(x, y) - Vec2::splat(0.5)).length() * 2.;
        (255. * (1. - distance * distance).max(0.).powi(3)) as u8
    });
    for (x, y, radius, tint) in [
        (0.06, 0.04, 0.56, BLUE.gamma_multiply(0.33)),
        (1.03, 0.77, 0.61, JADE.gamma_multiply(0.31)),
        (0.66, 0.98, 0.51, BLUE.gamma_multiply(0.24)),
    ] {
        let center = rect.lerp_inside(vec2(x, y));
        let area = Rect::from_center_size(center, Vec2::splat(rect.height() * radius * 2.));
        painter.image(
            glow,
            area,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            tint,
        );
    }
}

pub fn glass_panel(ui: &mut Ui, padding: i8, body: impl FnOnce(&mut Ui)) {
    let background = ui.painter().add(Shape::Noop);
    let rect = Frame::new()
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        })
        .response
        .rect;
    if !ui.is_rect_visible(rect) {
        return;
    }

    ui.painter().set(background, glass_surface(ui, rect, 14));
}

fn glass_surface(ui: &Ui, rect: Rect, radius: u8) -> Shape {
    // White at 10% along the upper edge, easing into 6% at the bottom.
    let sheen = mask(ui.ctx(), "mozzie-sheen", [2, 64], |_, y| {
        (15. + 10. * (1. - y).powi(2)).round() as u8
    });
    let surface = epaint::RectShape::filled(rect, radius, Color32::WHITE)
        .with_texture(sheen, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)));
    let edge = Shape::rect_stroke(
        rect,
        radius,
        (1., Color32::from_white_alpha(28)),
        StrokeKind::Inside,
    );
    let top = Shape::line_segment(
        [
            rect.left_top() + vec2(radius as f32, 0.5),
            rect.right_top() + vec2(-(radius as f32), 0.5),
        ],
        (1., Color32::from_white_alpha(72)),
    );
    Shape::Vec(vec![surface.into(), edge, top])
}

pub fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    glass_panel(ui, 16, body);
}
pub fn label(ui: &mut Ui, t: impl Into<String>, size: f32, c: Color32) {
    ui.label(RichText::new(t).size(size).color(c));
}
pub fn section_title(ui: &mut Ui, title: &str) {
    let font = FontId::new(16., FontFamily::Name("semibold".into()));
    ui.label(RichText::new(title).font(font).color(TEXT));
}

pub fn motion_switch(ui: &mut Ui, enabled: &mut bool) {
    let (r, mut response) = ui.allocate_exact_size(vec2(46., 26.), Sense::click());
    if response.clicked() {
        *enabled = !*enabled;
        response.mark_changed();
    }
    response.widget_info(|| {
        WidgetInfo::selected(
            Role::Switch,
            ui.is_enabled(),
            *enabled,
            "Animate tabs and readings",
        )
    });
    let p = ui.painter();
    p.rect_filled(
        r,
        13.,
        if *enabled {
            JADE
        } else {
            Color32::from_rgb(75, 95, 121)
        },
    );
    let x = if *enabled {
        r.right() - 13.
    } else {
        r.left() + 13.
    };
    p.circle_filled(pos2(x, r.center().y), 10., Color32::WHITE);
    if response.hovered() || response.has_focus() {
        p.rect_stroke(r.expand(2.), 15., (1.5, BLUE_SOFT), StrokeKind::Outside);
    }
}

pub fn primary(ui: &mut Ui, t: &str) -> bool {
    ui.add(Button::new(RichText::new(t).strong().color(BG_DEEP)).fill(BLUE_SOFT))
        .clicked()
}
pub fn confirm(title: &str, body: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(body)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}
pub fn rail(ui: &mut Ui, page: &mut usize) {
    Panel::left("rail")
        .exact_size(224.)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().inner_margin(Margin {
            left: 16,
            right: 0,
            top: 16,
            bottom: 16,
        }))
        .show(ui, |ui| {
            glass_panel(ui, 12, |ui| {
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(36., 36.), Sense::hover());
                    for (x, c) in [(0., BLUE), (18., JADE_LIGHT)] {
                        let pt = |a, b| r.min + vec2(if x == 0. { a } else { 36. - a }, b);
                        ui.painter().add(Shape::convex_polygon(
                            vec![
                                pt(0., 3.),
                                pt(17., 13.),
                                pt(17., 31.),
                                pt(12., 22.),
                                pt(3., 17.),
                            ],
                            c,
                            Stroke::NONE,
                        ));
                    }
                    label(ui, "Mozzie", 27., TEXT);
                });
                ui.add_space(32.);
                for (i, title) in PAGES.iter().enumerate() {
                    let selected = *page == i;
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click());
                    response.widget_info(|| {
                        WidgetInfo::selected(Role::Button, ui.is_enabled(), selected, *title)
                    });
                    if response.clicked() {
                        *page = i;
                    }
                    let p = ui.painter();
                    if selected {
                        p.add(glass_surface(ui, r, 23));
                    } else if response.hovered() {
                        p.rect_filled(r, 23., Color32::from_white_alpha(12));
                    }
                    p.text(
                        r.left_center() + vec2(44., 0.),
                        Align2::LEFT_CENTER,
                        *title,
                        FontId::proportional(16.),
                        TEXT,
                    );
                    let c = if selected || response.has_focus() || response.hovered() {
                        BLUE_SOFT
                    } else {
                        TEXT_MUTED
                    };
                    if selected {
                        p.rect_filled(
                            Rect::from_center_size(r.left_center() + vec2(4., 0.), vec2(4., 22.)),
                            2.,
                            BLUE,
                        );
                    }
                    if response.has_focus() {
                        p.rect_stroke(r, 23., (2., BLUE_SOFT), StrokeKind::Inside);
                    }
                    let at = |x, y| r.left_center() + vec2(23. + x, y);
                    let line = |v: &[(f32, f32)]| {
                        p.add(Shape::line(
                            v.iter().map(|&(x, y)| at(x, y)).collect(),
                            Stroke::new(1.7, c),
                        ))
                    };
                    match i {
                        0 => {
                            for x in [-5., 5.] {
                                for y in [-5., 5.] {
                                    p.rect_filled(
                                        Rect::from_center_size(at(x, y), vec2(7., 7.)),
                                        2.,
                                        c,
                                    );
                                }
                            }
                        }
                        1 => {
                            line(&[
                                (-9., 6.),
                                (-7., -5.),
                                (7., -5.),
                                (9., 6.),
                                (5., 6.),
                                (3., 3.),
                                (-3., 3.),
                                (-5., 6.),
                                (-9., 6.),
                            ]);
                            line(&[(-6., -1.), (-2., -1.)]);
                            line(&[(-4., -3.), (-4., 1.)]);
                            p.circle_filled(at(4., -1.), 1.5, c);
                        }
                        2 => {
                            for (x, y) in [(-4., -6.), (4., 0.), (-2., 6.)] {
                                line(&[(-8., y), (8., y)]);
                                p.circle_filled(at(x, y), 2.6, c);
                            }
                        }
                        3 => {
                            for (x, y) in [(-6., 0.), (0., -7.), (6., -3.)] {
                                line(&[(x, 7.), (x, y)]);
                            }
                        }
                        4 => {
                            p.rect_stroke(
                                Rect::from_center_size(at(0., 0.), vec2(14., 18.)),
                                3.,
                                (1.5, c),
                                StrokeKind::Inside,
                            );
                            for y in [-4., 0., 4.] {
                                line(&[(-3., y), (3., y)]);
                            }
                        }
                        _ => {
                            p.circle_stroke(at(0., 0.), 7., (1.6, c));
                            p.circle_filled(at(0., 0.), 2.5, c);
                            for n in 0..8 {
                                let d = Vec2::angled(n as f32 * std::f32::consts::FRAC_PI_4);
                                p.line_segment(
                                    [at(0., 0.) + d * 7., at(0., 0.) + d * 10.],
                                    (2., c),
                                );
                            }
                        }
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    label(ui, "Local only", 14., TEXT_MUTED);
                });
            });
        });
}

#[test]
fn glass_text_meets_aa() {
    fn luminance(c: Color32) -> f64 {
        let linear = |byte: u8| {
            let x = f64::from(byte) / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
    }
    let check = |light, dark| {
        let ratio = (luminance(light) + 0.05) / (luminance(dark) + 0.05);
        assert!(ratio >= 4.5, "{light:?} on {dark:?}: {ratio:.2}");
    };
    // Bright blue rail, jade card and selected tab sampled at 1140 x 780.
    for background in [
        Color32::from_rgb(44, 72, 120),
        Color32::from_rgb(26, 77, 75),
        SURFACE_DARK_BLUE,
    ] {
        for text in [TEXT, TEXT_MUTED, BLUE_SOFT, JADE_LIGHT, WARN, DANGER] {
            check(text, background);
        }
    }
    check(TEXT, Color32::from_rgb(52, 77, 116));
    check(BLUE_SOFT, BG_DEEP);
}
