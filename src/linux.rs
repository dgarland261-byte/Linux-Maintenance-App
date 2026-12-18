use crate::{
    checks::{CARDS, Check},
    session::{Page, Session},
};
use eframe::egui::*;
use std::time::Duration;

fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
fn text(p: &Painter, pos: Pos2, label: &str, font: FontId, color: Color32) {
    p.text(pos, Align2::LEFT_CENTER, label, font, color);
}
fn font(n: f32) -> FontId {
    FontId::proportional(n)
}
fn fonts() -> FontDefinitions {
    let mut d = FontDefinitions::default();
    for (name, data) in [
        (
            "regular",
            include_bytes!("../assets/OpenSans-Regular.ttf").as_slice(),
        ),
        (
            "bold",
            include_bytes!("../assets/OpenSans-Bold.ttf").as_slice(),
        ),
    ] {
        d.font_data
            .insert(name.into(), FontData::from_static(data).into());
    }
    let family = d.families.get_mut(&FontFamily::Proportional).unwrap();
    family.insert(0, "regular".into());
    let mut strong = family.clone();
    strong.insert(0, "bold".into());
    d.families.insert(FontFamily::Name("bold".into()), strong);
    d
}

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/maintenance.png"))
                    .unwrap(),
            )
            .with_inner_size([1010., 750.])
            .with_min_inner_size([380., 440.]),
        ..Default::default()
    };
    eframe::run_native(
        "Maintenance",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            let img = image::load_from_memory(include_bytes!("../assets/alpine.png"))
                .unwrap()
                .into_rgba8();
            let hero = cc.egui_ctx.load_texture(
                "alpine",
                ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img),
                TextureOptions::LINEAR,
            );
            Ok(Box::new(Desktop {
                state: Session::default(),
                hero,
            }))
        }),
    )
}
struct Desktop {
    state: Session,
    hero: TextureHandle,
}
struct Colors {
    bg: Color32,
    panel: Color32,
    ink: Color32,
    muted: Color32,
    border: Color32,
    accent: Color32,
    soft: Color32,
}
impl Colors {
    fn new(dark: bool) -> Self {
        let [bg, panel, ink, muted, border, accent, soft] = if dark {
            [
                0x141521, 0x202133, 0xf7f7ff, 0xb0b2ca, 0x38394f, 0xb3a4ff, 0x343052,
            ]
        } else {
            [
                0xf6f7fc, 0xffffff, 0x1c2038, 0x626881, 0xe1e3ef, 0x6247d5, 0xefecff,
            ]
        };
        Self {
            bg: rgb(bg),
            panel: rgb(panel),
            ink: rgb(ink),
            muted: rgb(muted),
            border: rgb(border),
            accent: rgb(accent),
            soft: rgb(soft),
        }
    }
}
fn line(p: &Painter, at: Pos2, pts: &[(f32, f32)], c: Color32) {
    p.add(Shape::line(
        pts.iter().map(|&(x, y)| at + vec2(x, y)).collect(),
        Stroke::new(1.9, c),
    ));
}
fn icon(p: &Painter, at: Pos2, key: Check, c: Color32) {
    let a = at - vec2(12., 12.);
    let path = |pts: &[(f32, f32)]| line(p, a, pts, c);
    let rect = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(a + vec2(x, y), vec2(w, h)),
            2,
            Stroke::new(1.9, c),
            StrokeKind::Middle,
        );
    };
    match key {
        Check::System => {
            rect(2., 3., 20., 14.);
            path(&[(12., 17.), (12., 21.)]);
            path(&[(7., 21.), (17., 21.)]);
        }
        Check::Disk => {
            rect(2., 12., 20., 8.);
            path(&[(2., 14.), (6., 4.), (18., 4.), (22., 14.)]);
            for x in [6., 10.] {
                p.circle_filled(a + vec2(x, 16.), 1., c);
            }
        }
        Check::Memory => {
            rect(5., 5., 14., 14.);
            rect(9., 9., 6., 6.);
            for n in [9., 15.] {
                for (x, y) in [(2., 5.), (19., 22.)] {
                    path(&[(n, x), (n, y)]);
                    path(&[(x, n), (y, n)]);
                }
            }
        }
        Check::Battery => {
            rect(1., 6., 19., 12.);
            path(&[(23., 10.), (23., 14.)]);
            path(&[(12., 8.), (8., 12.), (13., 12.), (10., 16.)]);
        }
        Check::Updates => {
            for sign in [1., -1.] {
                let pts = (0..21)
                    .map(|i| {
                        let t = (i as f32 * 7. - 160.).to_radians();
                        at + vec2(t.cos(), t.sin()) * 9. * sign
                    })
                    .collect();
                p.add(Shape::line(pts, Stroke::new(2., c)));
                line(
                    p,
                    at,
                    &[
                        (8.5 * sign, -9. * sign),
                        (8.5 * sign, -3. * sign),
                        (2.5 * sign, -3. * sign),
                    ],
                    c,
                );
            }
        }
        Check::Large => path(&[
            (2., 19.),
            (2., 5.),
            (9., 5.),
            (12., 8.),
            (22., 8.),
            (22., 19.),
            (2., 19.),
            (2., 18.),
        ]),
        Check::Report => path(&[
            (0., 12.),
            (6., 12.),
            (10., 3.),
            (15., 21.),
            (18., 12.),
            (24., 12.),
        ]),
    }
}
fn hit(ui: &mut Ui, rect: Rect, id: &str) -> Response {
    let resp = ui
        .interact(rect, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, id));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.),
            10,
            Stroke::new(2., rgb(0x9083ff)),
            StrokeKind::Outside,
        );
    }
    resp
}
fn action(ui: &mut Ui, label: &str, primary: bool, c: &Colors) -> bool {
    let (fill, fg) = if primary {
        (rgb(0x6446d9), Color32::WHITE)
    } else {
        (c.soft, c.accent)
    };
    ui.add(
        Button::new(RichText::new(label).font(bold(14.)).color(fg))
            .min_size(vec2(112., 40.))
            .fill(fill)
            .corner_radius(9),
    )
    .clicked()
}
impl Desktop {
    fn header(&mut self, ui: &mut Ui, c: &Colors) {
        let state = &mut self.state;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::hover());
        let p = ui.painter().clone();
        let narrow = r.width() < 580.;
        let left = r.left_center() + vec2(if narrow { 32. } else { 54. }, 0.);
        p.rect_filled(
            Rect::from_center_size(left, vec2(36., 36.)),
            11,
            rgb(0x6547df),
        );
        icon(&p, left, Check::Report, Color32::WHITE);
        text(
            &p,
            left + vec2(28., -1.),
            "Maintenance",
            bold(if narrow { 16. } else { 20. }),
            c.ink,
        );
        let center = r.right_center() - vec2(if narrow { 31. } else { 54. }, 0.);
        let theme = Rect::from_center_size(center, vec2(38., 38.));
        let toggle = hit(ui, theme, "Toggle theme").on_hover_text("Switch theme");
        if toggle.hovered() {
            p.rect_filled(theme, 10, c.soft);
        }
        if state.dark {
            p.circle_stroke(center, 5., Stroke::new(2., c.ink));
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([center + d * 8., center + d * 11.], Stroke::new(1.8, c.ink));
            }
        } else {
            p.circle_filled(center, 9., c.ink);
            p.circle_filled(
                center + vec2(4., -4.),
                8.,
                if toggle.hovered() { c.soft } else { c.panel },
            );
        }
        if toggle.clicked() {
            state.dark = !state.dark;
        }
        let hist = Rect::from_center_size(center - vec2(90., 0.), vec2(110., 38.));
        if !matches!(state.page, Page::Busy(_)) {
            let home = state.page == Page::History;
            let label = if home { "Overview" } else { "History" };
            let response = hit(ui, hist, label);
            let col = if response.hovered() { c.accent } else { c.ink };
            let a = hist.left_center() + vec2(18., 0.);
            if home {
                line(&p, a, &[(3., -6.), (-3., 0.), (3., 6.)], col);
            } else {
                p.circle_stroke(a, 8., Stroke::new(1.7, col));
                line(&p, a, &[(0., -5.), (0., 0.), (4., 2.)], col);
            }
            text(&p, a + vec2(16., -1.), label, bold(14.), col);
            if response.clicked() {
                state.go(if home { Page::Home } else { Page::History });
            }
        }
    }
    fn home(&mut self, ui: &mut Ui, c: &Colors) {
        let width = ui.available_width();
        let narrow = width < 610.;
        let (hero, _) = ui.allocate_exact_size(
            vec2(width, if narrow { 180. } else { 204. }),
            Sense::hover(),
        );
        let p = ui.painter().clone();
        Image::new(&self.hero).corner_radius(18).paint_at(ui, hero);
        if narrow {
            p.rect_filled(hero, 18, Color32::from_black_alpha(62));
        }
        let a = hero.min
            + vec2(
                if narrow { 21. } else { 34. },
                if narrow { 38. } else { 50. },
            );
        text(
            &p,
            a,
            "System overview",
            bold(if narrow { 25. } else { 32. }),
            Color32::WHITE,
        );
        text(
            &p,
            a + vec2(0., 37.),
            if narrow {
                "Five checks in one report."
            } else {
                "Run five checks in one diagnostic report."
            },
            font(15.),
            rgb(0xe3e0ff),
        );
        let run = Rect::from_min_size(a + vec2(0., 70.), vec2(184., 46.));
        let click = hit(ui, run, "Run diagnostics");
        p.rect_filled(
            run,
            10,
            if click.hovered() {
                rgb(0xeeeaff)
            } else {
                Color32::WHITE
            },
        );
        icon(
            &p,
            run.left_center() + vec2(25., 0.),
            Check::Report,
            rgb(0x593bd2),
        );
        text(
            &p,
            run.left_center() + vec2(46., -1.),
            "Run diagnostics",
            bold(14.),
            rgb(0x433098),
        );
        if click.clicked() {
            self.state.go(Page::Preview(Check::Report));
        }
        let (heading, _) = ui.allocate_exact_size(vec2(width, 68.), Sense::hover());
        text(
            &p,
            heading.left_center(),
            "Individual checks",
            bold(20.),
            c.ink,
        );
        let a = heading.right_center() - vec2(94., 0.);
        let green = if self.state.dark {
            rgb(0x62ddbd)
        } else {
            rgb(0x117969)
        };
        line(
            &p,
            a,
            &[
                (0., -6.),
                (7., -9.),
                (14., -6.),
                (13., 2.),
                (7., 8.),
                (1., 2.),
                (0., -6.),
            ],
            green,
        );
        line(&p, a, &[(4., -1.), (6., 1.), (10., -3.)], green);
        text(&p, a + vec2(22., -1.), "Read-only", bold(13.), green);
        let cols = if width >= 720. {
            3
        } else if width >= 475. {
            2
        } else {
            1
        };
        let gap = 16.;
        let w = (width - gap * (cols - 1) as f32) / cols as f32;
        for row in CARDS.chunks(cols) {
            let (r, _) = ui.allocate_exact_size(vec2(width, 148.), Sense::hover());
            for (i, &key) in row.iter().enumerate() {
                let rect =
                    Rect::from_min_size(r.min + vec2(i as f32 * (w + gap), 0.), vec2(w, 148.));
                let resp = hit(ui, rect, key.name());
                let hot = resp.hovered() || resp.has_focus();
                p.rect_filled(
                    rect.translate(vec2(0., 2.)),
                    15,
                    Color32::from_black_alpha(6),
                );
                p.rect(
                    rect,
                    15,
                    c.panel,
                    Stroke::new(1., if hot { c.accent } else { c.border }),
                    StrokeKind::Inside,
                );
                let color =
                    rgb([0x6551db, 0x2374d5, 0x058778, 0x208449, 0xcf7018, 0xd14b80][key as usize]);
                let center = rect.min + vec2(42., 40.);
                p.rect_filled(
                    Rect::from_center_size(center, vec2(44., 44.)),
                    13,
                    color.gamma_multiply(if self.state.dark { 0.23 } else { 0.10 }),
                );
                icon(
                    &p,
                    center,
                    key,
                    if self.state.dark {
                        color.lerp_to_gamma(Color32::WHITE, 0.35)
                    } else {
                        color
                    },
                );
                line(
                    &p,
                    rect.right_top() + vec2(-30., 31.),
                    &[(-5., 5.), (5., -5.), (-5., -5.), (5., -5.), (5., 5.)],
                    if hot { c.accent } else { c.muted },
                );
                text(&p, rect.min + vec2(20., 88.), key.name(), bold(17.), c.ink);
                let hint = self
                    .state
                    .history
                    .iter()
                    .find(|e| e.check == key)
                    .map(|e| format!("{}  ·  {}", e.result.status.label(), e.time))
                    .unwrap_or_else(|| key.hint().into());
                text(&p, rect.min + vec2(20., 116.), &hint, font(14.), c.muted);
                if resp.clicked() {
                    self.state.go(Page::Preview(key));
                }
            }
            ui.add_space(gap);
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Checks run only when you ask.")
                    .size(13.)
                    .color(c.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                        .size(13.)
                        .color(c.muted),
                );
            });
        });
    }
}

fn subpage(ui: &mut Ui, s: &mut Session, c: &Colors) {
    let page = s.page;
    ui.spacing_mut().item_spacing = vec2(12., 16.);
    ui.spacing_mut().button_padding = vec2(15., 7.);
    if !matches!(page, Page::Busy(_)) && action(ui, "‹  Overview", false, c) {
        s.go(Page::Home);
        return;
    }
    Frame::new().fill(c.panel).stroke(Stroke::new(1.,c.border)).inner_margin(24).corner_radius(16).show(ui,|ui|{
        ui.set_width(ui.available_width());
        let title=match page{
            Page::Home=>return,
            Page::History=>"Session history",
            Page::Busy(k)|Page::Preview(k)=>k.name(),
            Page::Detail(i)=>s.history[i].check.name(),
            Page::Save(_)=>"Save report",
            Page::Confirm(_)=>"Confirm new report",
        };
        ui.label(RichText::new(title).font(bold(25.)).color(c.ink));
        match page{
            Page::History=>{
                ui.label("The last 20 results stay in memory until you close the app or clear history.");
                if s.history.is_empty(){ui.label("No checks yet.");}
                else{
                    if action(ui,"Clear history",false,c){s.history.clear();return;}
                    for i in 0..s.history.len(){
                        let e=&s.history[i];
                        let label=format!("{}     {}     ·     {}",e.time,e.check.name(),e.result.status.label());
                        if action(ui,&label,false,c){s.go(Page::Detail(i));}
                    }
                }
            }
            Page::Preview(k)=>{
                ui.label(k.scope());
                if k==Check::Report{ui.label(Check::Updates.scope());}
                if k==Check::Large{
                    ui.label(format!("Home: {:?}",dirs::home_dir().unwrap_or_default()));
                    ui.horizontal_wrapped(|ui|{
                        ui.label("Minimum size");
                        for n in [100,500,1024]{ui.selectable_value(&mut s.mib,n,format!("{n} MiB"));}
                    });
                }
                ui.label(RichText::new("Read-only · Nothing is saved or uploaded.").color(c.muted));
                if action(ui,"Run check",true,c){s.start();}
            }
            Page::Busy(_)=>{
                ui.spinner();
                if action(ui,"Cancel",false,c){s.stop();}
            }
            Page::Detail(i)=>{
                let e=&s.history[i];
                let key=e.check;
                ui.label(RichText::new(format!("{}   ·   {}   ·   {}",e.time,e.result.status.label(),e.result.summary)).font(bold(16.)).color(c.accent));
                if let Some(f)=e.result.usage{
                    ui.label(format!("{:.1}% used",100.*f)); ui.add(ProgressBar::new(f).fill(c.accent).desired_height(9.));
                }
                ui.horizontal_wrapped(|ui|{
                    if key==Check::Report && action(ui,"Save report",true,c){s.go(Page::Save(i));}
                    if action(ui,"Run again",false,c){s.go(Page::Preview(key));}
                });
                if !s.note.is_empty(){ui.label(&s.note);}
                ui.separator();
                ui.add(Label::new(RichText::new(&s.history[i].result.text).size(15.)).selectable(true).wrap());
                return;
            }
            Page::Save(i)=>{
                ui.label("Enter a new local text file path.");
                ui.add(TextEdit::singleline(&mut s.path).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui|{
                    if action(ui,"Review path",true,c){s.submit_path();}
                    if action(ui,"Cancel",false,c){s.go(Page::Detail(i));}
                });
            }
            Page::Confirm(i)=>{
                ui.label(s.confirmation(i));
                ui.horizontal_wrapped(|ui|{
                    if action(ui,"Create report",true,c){s.save();}
                    if action(ui,"Cancel",false,c){s.go(Page::Detail(i));}
                });
            }
            Page::Home=>{}
        }
        if !s.note.is_empty(){ui.label(&s.note);}
    });
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.state.poll();
        if matches!(self.state.page, Page::Busy(_)) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let c = Colors::new(self.state.dark);
        let mut visuals = if self.state.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.override_text_color = Some(c.ink);
        visuals.selection.bg_fill = c.soft;
        ctx.set_visuals(visuals);
        TopBottomPanel::top("header")
            .frame(Frame::new().fill(c.panel))
            .show(ctx, |ui| self.header(ui, &c));
        CentralPanel::default()
            .frame(Frame::new().fill(c.bg))
            .show(ctx, |ui| {
                let pad = if ui.available_width() < 580. { 16 } else { 36 };
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt(match self.state.page {
                        Page::Home => 0,
                        Page::History => 1,
                        Page::Detail(_) => 2,
                        _ => 3,
                    })
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.set_max_width(ui.available_width().min(1100.));
                            Frame::new()
                                .inner_margin(Margin::symmetric(pad, 24))
                                .show(ui, |ui| {
                                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                        ui.style_mut().override_font_id = Some(font(15.));
                                        ui.spacing_mut().item_spacing.y = 0.;
                                        if self.state.page == Page::Home {
                                            self.home(ui, &c);
                                        } else {
                                            subpage(ui, &mut self.state, &c);
                                        }
                                    });
                                });
                        });
                    });
            });
    }
}
