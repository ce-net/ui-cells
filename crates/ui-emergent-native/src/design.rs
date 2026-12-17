use crate::mesh::Mesh;
use eframe::egui::*;
#[derive(Copy, Clone)]
pub struct Ink {
    pub bg: Color32,
    pub paper: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub sub: Color32,
    pub blue: Color32,
    pub tint: Color32,
    pub good: Color32,
    pub warn: Color32,
}
impl Ink {
    pub fn new(dark: bool) -> Self {
        let c = Color32::from_rgb;
        if dark {
            Self {
                bg: c(15, 22, 31),
                paper: c(23, 32, 44),
                line: c(48, 64, 82),
                ink: c(234, 241, 250),
                sub: c(167, 186, 206),
                blue: c(110, 184, 255),
                tint: c(28, 52, 79),
                good: c(87, 209, 164),
                warn: c(250, 138, 117),
            }
        } else {
            Self {
                bg: c(242, 245, 248),
                paper: Color32::WHITE,
                line: c(211, 220, 229),
                ink: c(21, 37, 57),
                sub: c(76, 96, 118),
                blue: c(17, 86, 187),
                tint: c(231, 241, 255),
                good: c(0, 116, 88),
                warn: c(178, 59, 35),
            }
        }
    }
    pub fn apply(self, ctx: &Context, dark: bool) {
        let mut v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = self.paper;
        v.window_fill = self.paper;
        v.extreme_bg_color = self.bg;
        v.override_text_color = Some(self.ink);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.line);
        v.widgets.inactive.weak_bg_fill = self.bg;
        v.widgets.inactive.bg_fill = self.line;
        v.widgets.hovered.weak_bg_fill = self.tint;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.blue);
        v.selection.bg_fill = if dark {
            Color32::from_rgb(28, 68, 119)
        } else {
            self.tint
        };
        v.selection.stroke = Stroke::new(1.0_f32, self.ink);
        v.hyperlink_color = self.blue;
        ctx.set_theme(if dark {
            ThemePreference::Dark
        } else {
            ThemePreference::Light
        });
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = vec2(9., 7.);
            s.spacing.button_padding = vec2(11., 7.);
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
        });
    }
    pub fn card(self) -> Frame {
        Frame::new()
            .fill(self.paper)
            .stroke(Stroke::new(1.0_f32, self.line))
            .corner_radius(9)
            .inner_margin(18)
    }
    pub fn label(self, s: impl Into<String>) -> RichText {
        RichText::new(s).color(self.sub).size(13.)
    }
    pub fn cap(self, s: impl Into<String>) -> RichText {
        RichText::new(s).monospace().size(11.5).color(self.sub)
    }
    pub fn button(self, label: &str, selected: bool) -> Button<'_> {
        Button::new(
            RichText::new(label)
                .color(if selected { self.blue } else { self.sub })
                .strong(),
        )
        .fill(if selected {
            self.tint
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(6)
    }
    pub fn primary(self, label: &str) -> Button<'_> {
        Button::new(RichText::new(label).strong().color(Color32::WHITE))
            .fill(Color32::from_rgb(19, 90, 190))
            .corner_radius(6)
    }
}

pub fn logo(ui: &mut Ui, _p: Ink) {
    let (r, _) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
    let g = ui.painter();
    g.rect_filled(r, 8, Color32::from_rgb(20, 85, 173));
    let o = r.center();
    for (i, j) in [(0, 1), (0, 2), (1, 2), (1, 3), (2, 3)] {
        let pts = [
            o + vec2(0., -10.),
            o + vec2(-9., 2.),
            o + vec2(9., 2.),
            o + vec2(0., 10.),
        ];
        g.line_segment([pts[i], pts[j]], Stroke::new(1.4_f32, Color32::WHITE));
        for idx in [i, j] {
            g.circle_filled(
                pts[idx],
                2.2,
                if idx == 0 {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(214, 235, 255)
                },
            );
        }
    }
}

pub fn topology(ui: &mut Ui, p: Ink, m: &Mesh, local: &str) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 206.), Sense::hover());
    let g = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    g.rect_filled(r, 6, p.bg);
    for i in 0..=(w / 18.) as usize {
        for j in 0..12 {
            g.circle_filled(
                r.min + vec2(9. + 18. * i as f32, 8. + 18. * j as f32),
                0.95,
                p.line,
            );
        }
    }
    let c = r.center();
    if m.machines.len() > 7 {
        g.text(
            r.center_top() + vec2(0., 15.),
            Align2::CENTER_CENTER,
            format!("+{} more", m.machines.len() - 7),
            FontId::monospace(11.),
            p.sub,
        );
    }
    for rad in [42., 74., 99.] {
        g.circle_stroke(c, rad, Stroke::new(1.0_f32, p.line));
    }
    let mut nodes = vec![(local.to_owned(), true, "This device".to_owned())];
    for node in m.machines.iter().take(7) {
        nodes.push((
            node.name.clone(),
            node.online,
            if node.online {
                node.detail.clone()
            } else {
                "Offline".into()
            },
        ));
    }
    let rows = nodes.len().div_ceil(2).max(2);
    let h = r.height() / rows as f32;
    for (i, (label, on, detail)) in nodes.into_iter().enumerate() {
        let x = if i % 2 == 0 { 0.165 } else { 0.835 };
        let b = r.min + vec2(w * x, h * (0.5 + (i / 2) as f32));
        let col = if on { p.blue } else { p.sub };
        let x1 = c.x + (b.x - c.x) * 0.46;
        let pts = [c, pos2(x1, c.y), pos2(x1, b.y), b];
        for pair in pts.windows(2) {
            if on {
                g.line_segment([pair[0], pair[1]], Stroke::new(1.6_f32, p.blue));
            } else {
                g.extend(Shape::dashed_line(
                    pair,
                    Stroke::new(1.0_f32, p.sub),
                    4.,
                    4.,
                ))
            }
        }
        let tile = Rect::from_center_size(b, vec2((w * 0.295).min(152.), (h - 8.).min(50.)));
        g.rect(
            tile,
            6,
            p.paper,
            Stroke::new(1.0_f32, if on { p.blue } else { p.line }),
            StrokeKind::Inside,
        );
        let x = tile.left() + 13.;
        g.circle_filled(pos2(x, b.y - 8.), 3., if on { p.good } else { p.sub });
        let n = ((tile.width() - 28.) / 7.).floor() as usize;
        g.text(
            pos2(x + 10., b.y - 8.),
            Align2::LEFT_CENTER,
            label.chars().take(n).collect::<String>(),
            FontId::proportional(13.),
            p.ink,
        );
        g.text(
            pos2(x + 10., b.y + 10.),
            Align2::LEFT_CENTER,
            detail.chars().take(n).collect::<String>(),
            FontId::proportional(11.5),
            col,
        );
    }
    g.circle_filled(c, 36., p.tint);
    g.circle_stroke(c, 36., Stroke::new(1.5_f32, p.blue));
    g.text(
        c + vec2(0., -7.),
        Align2::CENTER_CENTER,
        "CE-Net",
        FontId::proportional(15.),
        p.blue,
    );
    g.text(
        c + vec2(0., 9.),
        Align2::CENTER_CENTER,
        "MESH",
        FontId::monospace(10.),
        p.sub,
    );
}

fn number(val: Option<f64>, suffix: &str) -> String {
    val.filter(|v| v.is_finite())
        .map_or_else(|| "—".to_owned(), |v| format!("{v:.0} {suffix}"))
}
pub fn sensors(ui: &mut Ui, p: Ink, m: &Mesh) {
    let t = &m.thermal;
    ui.columns(4, |cols| {
        for (i, (label, value)) in [
            ("CPU TEMP", number(t.cpu, "°C")),
            ("FAN", number(t.fan, "RPM")),
            ("BATTERY", number(t.battery, "°C")),
            ("CPU LOAD", number(t.usage, "%")),
        ]
        .into_iter()
        .enumerate()
        {
            cols[i].label(p.cap(label));
            cols[i].label(RichText::new(value).strong().size(17.));
        }
    });
    ui.label(p.label(
        if t.cpu.is_none() && t.battery.is_none() && t.fan.is_none() {
            "Waiting for a live CE OS thermal sample"
        } else if t.power == Some(true) {
            "On battery   ·   Unavailable readings are shown as —"
        } else {
            "Live device sensors"
        },
    ));
}
