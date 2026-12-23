use eframe::egui::*;
pub const BG_DEEP: Color32 = Color32::from_rgb(7, 17, 31);
pub const BG_NAVY: Color32 = Color32::from_rgb(11, 27, 51);
pub const SURFACE_DARK_BLUE: Color32 = Color32::from_rgb(18, 48, 90);
pub const BLUE: Color32 = Color32::from_rgb(47, 123, 255);
pub const BLUE_SOFT: Color32 = Color32::from_rgb(127, 178, 255);
pub const JADE: Color32 = Color32::from_rgb(0, 166, 126);
pub const JADE_LIGHT: Color32 = Color32::from_rgb(95, 224, 184);
pub const TEXT: Color32 = Color32::from_rgb(232, 241, 255);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(141, 164, 196);
pub const WARN: Color32 = Color32::from_rgb(242, 184, 75);
pub const DANGER: Color32 = Color32::from_rgb(255, 107, 107);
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
pub fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(BG_NAVY)
        .stroke((1., BORDER))
        .corner_radius(14)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}
pub fn label(ui: &mut Ui, t: impl Into<String>, size: f32, c: Color32) {
    ui.label(RichText::new(t).size(size).color(c));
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
        .exact_size(196.)
        .resizable(false)
        .frame(Frame::new().fill(BG_NAVY).inner_margin(16))
        .show(ui, |ui| {
            ui.add_space(12.);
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
                let response = ui.add_sized(
                    [ui.available_width(), 46.],
                    Button::new(*title)
                        .fill(if selected { SURFACE_DARK_BLUE } else { BG_NAVY })
                        .stroke(Stroke::NONE),
                );
                if response.clicked() {
                    *page = i;
                }
                let r = response.rect;
                let p = ui.painter();
                let c = if selected || response.has_focus() || response.hovered() {
                    BLUE_SOFT
                } else {
                    TEXT_MUTED
                };
                if selected {
                    p.rect_filled(
                        Rect::from_center_size(r.left_center() + vec2(2., 0.), vec2(4., 22.)),
                        2.,
                        BLUE,
                    );
                }
                if response.has_focus() {
                    p.rect_stroke(r, 14., (2., BLUE_SOFT), StrokeKind::Inside);
                }
                let at = |x, y| r.left_center() + vec2(20. + x, y);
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
                            p.line_segment([at(0., 0.) + d * 7., at(0., 0.) + d * 10.], (2., c));
                        }
                    }
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                label(ui, "Local only", 14., TEXT_MUTED);
            });
        });
}
