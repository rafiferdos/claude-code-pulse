//! The settings window (`--settings`): every option, and a layout editor that
//! previews the real card with made-up sessions. Each change is saved at once;
//! the card and the agent pick it up from the config file.

mod editor;

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

use crate::card::theme::PLAN;
use crate::config::{self, Celebration, Config, FullscreenMode, LaunchMode, Mascot, MotionPreset, ThemeChoice, WindowMode};
use crate::data::model::Source;
use crate::data::{Feed, FeedSettings};
use crate::layout::model::TierId;

const MUTEX: &str = "Local\\ClaudePulseSettings";
const TITLE: &str = "Pulse settings";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Card,
    Layout,
    Motion,
    Sounds,
    Smart,
    Data,
    About,
}

impl Page {
    const ALL: [Page; 8] = [Page::General, Page::Card, Page::Layout, Page::Motion, Page::Sounds, Page::Smart, Page::Data, Page::About];
    fn label(self) -> &'static str {
        match self {
            Page::General => "General",
            Page::Card => "Card",
            Page::Layout => "Layout",
            Page::Motion => "Motion",
            Page::Sounds => "Sounds",
            Page::Smart => "Smart behaviour",
            Page::Data => "Data sources",
            Page::About => "About",
        }
    }
    fn from_arg(s: &str) -> Page {
        Page::ALL.into_iter().find(|p| p.label().to_lowercase().starts_with(&s.to_lowercase())).unwrap_or(Page::General)
    }
}

fn arg_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

pub fn handle_cli_mode(args: &[String]) -> bool {
    if !args.iter().any(|a| a == "--settings") {
        return false;
    }
    let page = arg_after(args, "--page").map(Page::from_arg).unwrap_or(Page::General);
    let tier = arg_after(args, "--tier").and_then(|t| TierId::ALL.into_iter().find(|x| x.label().eq_ignore_ascii_case(t)));
    let idle = args.iter().any(|a| a == "--idle");
    let Some(_instance) = crate::win::claim(MUTEX) else {
        // Already open: bring it forward.
        let title = crate::win::wide(TITLE);
        unsafe {
            if let Ok(h) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(windows::core::PCWSTR::null(), windows::core::PCWSTR(title.as_ptr())) {
                crate::win::bring_forward(h);
            }
        }
        return true;
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(TITLE).with_app_id("ClaudePulse.Settings").with_inner_size([1280.0, 840.0]).with_min_inner_size([880.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "ClaudePulse.Settings",
        options,
        Box::new(move |cc| {
            crate::fonts::install(&cc.egui_ctx);
            if let Some(hwnd) = crate::card::window_of(cc) {
                crate::fonts::set_window_icon(hwnd);
            }
            let mut app = Settings::new(&cc.egui_ctx);
            app.page = page;
            if let Some(t) = tier {
                app.editor.tier = t;
            }
            app.editor.live = !idle;
            Ok(Box::new(app))
        }),
    );
    true
}

pub struct Settings {
    config: Config,
    watch: config::Watch,
    page: Page,
    editor: editor::Editor,
    feed: Feed,
    hook_error: Option<String>,
    hotkey_errors: Vec<String>,
    hotkey_drafts: [String; 6],
    last_status: Instant,
    dark: Option<(bool, String, String)>,
}

impl Settings {
    fn new(ctx: &egui::Context) -> Self {
        let config = config::load();
        let repaint = ctx.clone();
        let feed = Feed::start(FeedSettings { usage_polling: config.data.usage_polling, stats: false }, move || repaint.request_repaint());
        let h = &config.hotkeys;
        let hotkey_drafts = [h.toggle.clone(), h.next.clone(), h.prev.clone(), h.mode.clone(), h.peek.clone(), h.edit.clone()];
        Self {
            watch: config::Watch::new(),
            page: Page::General,
            editor: editor::Editor::default(),
            feed,
            hook_error: None,
            hotkey_errors: Vec::new(),
            hotkey_drafts,
            last_status: Instant::now() - Duration::from_secs(10),
            dark: None,
            config,
        }
    }

    fn save(&mut self) {
        config::save(&self.config);
        self.watch.saved();
    }

    fn style(&mut self, ctx: &egui::Context) {
        let dark = crate::card::skins::is_dark(self.config.card.theme);
        let key = (dark, self.config.card.skin.clone(), self.config.card.custom.join(""));
        if self.dark.as_ref() == Some(&key) {
            return;
        }
        self.dark = Some(key);
        let (t, _) = crate::card::skins::resolve(&self.config.card, dark);
        let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = t.surface;
        v.window_fill = t.surface;
        v.extreme_bg_color = t.well;
        v.faint_bg_color = t.muted;
        v.selection.bg_fill = PLAN.gamma_multiply(if dark { 0.55 } else { 0.35 });
        v.selection.stroke = Stroke::new(1.0, PLAN);
        v.hyperlink_color = PLAN;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(4);
        }
        let border = if dark { Color32::from_rgb(0x44, 0x40, 0x3C) } else { Color32::from_rgb(0xD6, 0xD3, 0xD1) };
        v.widgets.inactive.weak_bg_fill = t.surface;
        v.widgets.inactive.bg_fill = t.well;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
        v.widgets.hovered.weak_bg_fill = t.well;
        v.widgets.hovered.bg_fill = t.well;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, PLAN.gamma_multiply(0.7));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.fg);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, t.fg);
        ctx.set_visuals(v);
        ctx.all_styles_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 26.0;
            s.spacing.slider_width = 150.0;
        });
    }

    fn general(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        section(ui, "Startup", |ui| {
            if row(ui, "Start with Windows", "Runs Pulse in the notification area when you sign in.", |ui| toggle(ui, &mut self.config.launch.start_with_windows).changed()) {
                crate::win::set_autostart(self.config.launch.start_with_windows);
                changed = true;
            }
        });
        section(ui, "When the card shows", |ui| {
            changed |= row(ui, "Show the card", "What brings the card up on its own.", |ui| {
                let mut c = false;
                egui::ComboBox::from_id_salt("launch").selected_text(self.config.launch.mode.label()).width(260.0).show_ui(ui, |ui| {
                    for m in LaunchMode::ALL {
                        c |= ui.selectable_value(&mut self.config.launch.mode, m, m.label()).changed();
                    }
                });
                c
            });
            if self.config.launch.mode == LaunchMode::WhenAway {
                changed |= row(ui, "Wait before showing", "Seconds after you leave a working session's window.", |ui| ui.add(egui::Slider::new(&mut self.config.launch.away_delay, 0..=30).suffix(" s")).changed());
                changed |= row(ui, "Hide when you're back", "Closes the card when you return to that window (unless you pinned it).", |ui| toggle(ui, &mut self.config.launch.hide_on_return).changed());
            }
            changed |= row(ui, "Pop up when a session needs you", "Permission prompts and questions bring the card up, even in Manual mode.", |ui| toggle(ui, &mut self.config.launch.attention_popups).changed());
        });
        section(ui, "Hotkeys", |ui| {
            let names = ["Show or hide the card", "Next session", "Previous session", "Cycle window mode", "Peek (5 s on top)", "Edit the layout on the card"];
            for (i, name) in names.iter().enumerate() {
                let valid = self.hotkey_drafts[i].trim().is_empty() || crate::agent::hotkeys::parse(&self.hotkey_drafts[i]).is_some();
                let about = if valid { "Like Win+Alt+P. Leave empty to turn off." } else { "Not a key combination: use modifiers (Win, Alt, Ctrl, Shift) plus one key." };
                let edited = row(ui, name, about, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.hotkey_drafts[i]).desired_width(180.0).text_color(if valid { ui.visuals().text_color() } else { Color32::from_rgb(0xEF, 0x44, 0x44) }));
                    r.lost_focus() || (r.changed() && !r.has_focus())
                });
                if edited && valid {
                    let k = &mut self.config.hotkeys;
                    let slot = [&mut k.toggle, &mut k.next, &mut k.prev, &mut k.mode, &mut k.peek, &mut k.edit];
                    if *slot[i] != self.hotkey_drafts[i] {
                        *slot[i] = self.hotkey_drafts[i].trim().to_string();
                        changed = true;
                    }
                }
            }
            if !self.hotkey_errors.is_empty() {
                for e in &self.hotkey_errors {
                    ui.label(RichText::new(format!("⚠ {e}")).color(Color32::from_rgb(0xFB, 0xBF, 0x24)));
                }
            }
            if !crate::win::running(crate::agent::AGENT_MUTEX) {
                ui.label(RichText::new("Pulse isn't running in the tray, so hotkeys are off.").weak());
            }
        });
        changed
    }

    fn card(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let c = &mut self.config.card;
        let s = &mut self.config.smart;
        section(ui, "Hot corner", |ui| {
            changed |= row(ui, "Tuck into a corner", "Rest the pointer in that corner of the screen to bring the card out. Esc, or moving away, tucks it back.", |ui| {
                let mut ch = false;
                egui::ComboBox::from_id_salt("dock").selected_text(c.dock.corner.label()).width(160.0).show_ui(ui, |ui| {
                    for k in config::Corner::ALL {
                        ch |= ui.selectable_value(&mut c.dock.corner, k, k.label()).changed();
                    }
                });
                ch
            });
            if c.dock.on() {
                changed |= row(ui, "Hold for", "How long the pointer rests in the corner first.", |ui| ui.add(egui::Slider::new(&mut c.dock.hold, 0.2..=2.0).suffix(" s")).changed());
                changed |= row(ui, "Size when it comes out", "Smart: large when a session needs you, medium while one works, small otherwise.", |ui| {
                    let mut ch = false;
                    ui.horizontal(|ui| {
                        for k in config::DockSize::ALL {
                            ch |= ui.selectable_value(&mut c.dock.size, k, k.label()).changed();
                        }
                    });
                    ch
                });
                changed |= row(ui, "Knock when a session needs you", "The tucked card taps out from its corner.", |ui| toggle(ui, &mut c.dock.knock).changed());
            }
        });
        section(ui, "Transparency", |ui| {
            changed |= row(ui, "Opacity", "How solid the card is while you use it.", |ui| ui.add(egui::Slider::new(&mut c.opacity, 0.3..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed());
            changed |= row(ui, "Fade when left alone", "When the pointer hasn't been over the card for a while. Hover brings it back.", |ui| toggle(ui, &mut s.auto_dim).changed());
            if s.auto_dim {
                changed |= row(ui, "Faintest", "", |ui| ui.add(egui::Slider::new(&mut s.rest_opacity, 0.4..=1.0).custom_formatter(|v, _| format!("{:.0}% visible", v * 100.0))).changed());
                changed |= row(ui, "Start fading after", "", |ui| ui.add(egui::Slider::new(&mut s.rest_after, 2.0..=120.0).logarithmic(true).suffix(" s")).changed());
            }
        });
        section(ui, "Position", |ui| {
            if c.dock.on() {
                ui.label(egui::RichText::new("Off while the card is tucked into a corner.").weak());
                return;
            }
            let mut auto = s.dodge || s.find_space;
            if row(ui, "Move by itself", "Off keeps the card exactly where you put it.", |ui| toggle(ui, &mut auto).changed()) {
                s.dodge = auto;
                s.find_space = auto;
                changed = true;
            }
            if auto {
                changed |= row(ui, "Dodge what you're working on", "Moves aside when your text cursor or focused field goes under the card, and comes back after.", |ui| toggle(ui, &mut s.dodge).changed());
                changed |= row(ui, "Find free space", "When windows cover the card and none is maximized, it moves to a clear spot nearby, and back home when that's clear.", |ui| toggle(ui, &mut s.find_space).changed());
            }
        });
        section(ui, "Window", |ui| {
            changed |= row(ui, "Window mode", "On top stays over everything; Normal lets other windows cover it; Desktop keeps it under all windows.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for m in WindowMode::ALL {
                        ch |= ui.selectable_value(&mut c.window_mode, m, m.label()).changed();
                    }
                });
                ch
            });
            changed |= row(ui, "Keep open", "Don't close the card on its own.", |ui| toggle(ui, &mut c.pinned).changed());
            changed |= row(ui, "Size", "Scales everything on the card.", |ui| ui.add(egui::Slider::new(&mut c.scale, 0.75..=1.5).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed());
            changed |= row(ui, "Rounded corners", "", |ui| toggle(ui, &mut c.rounded).changed());
        });
        section(ui, "Look", |ui| {
            changed |= row(ui, "Skin", "The card's colours. Each has a light and a dark side.", |ui| {
                let mut ch = false;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    let dark = crate::card::skins::is_dark(c.theme);
                    for skin in crate::card::skins::SKINS.iter() {
                        let mut probe = c.clone();
                        probe.skin = skin.name.into();
                        probe.accent_source = config::AccentSource::Skin;
                        let (t, accent) = crate::card::skins::resolve(&probe, dark);
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(92.0, 40.0), egui::Sense::click());
                        let selected = c.skin.eq_ignore_ascii_case(skin.name);
                        ui.painter().rect_filled(rect, 8, t.surface);
                        ui.painter().rect_stroke(rect, 8, Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { accent } else { t.muted }), egui::StrokeKind::Inside);
                        ui.painter().rect_filled(egui::Rect::from_min_size(rect.left_bottom() + egui::vec2(8.0, -11.0), egui::vec2(46.0, 4.0)), 2, accent);
                        ui.painter().text(rect.left_top() + egui::vec2(8.0, 7.0), egui::Align2::LEFT_TOP, skin.name, egui::FontId::proportional(11.5), t.fg);
                        if resp.on_hover_text(skin.about).clicked() {
                            c.skin = skin.name.into();
                            ch = true;
                        }
                    }
                    if ui.selectable_label(c.skin.eq_ignore_ascii_case("custom"), "Custom…").clicked() {
                        c.skin = "Custom".into();
                        ch = true;
                    }
                });
                ch
            });
            if c.skin.eq_ignore_ascii_case("custom") {
                changed |= row(ui, "Custom colours", "Background, panels, wells, text, quiet text, outlines, errors.", |ui| {
                    let mut ch = false;
                    let dark = crate::card::skins::is_dark(c.theme);
                    let (t, _) = crate::card::skins::resolve(c, dark);
                    let now = [t.surface, t.muted, t.well, t.fg, t.muted_fg, t.ring, t.destructive];
                    c.custom.resize(7, String::new());
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in ["Background", "Panels", "Wells", "Text", "Quiet text", "Outlines", "Errors"].iter().enumerate() {
                            let mut col = now[i];
                            if egui::color_picker::color_edit_button_srgba(ui, &mut col, egui::color_picker::Alpha::Opaque).on_hover_text(*name).changed() {
                                c.custom[i] = format!("#{:02X}{:02X}{:02X}", col.r(), col.g(), col.b());
                                ch = true;
                            }
                        }
                        if ui.small_button("Copy").on_hover_text("Copy these colours to share").clicked() {
                            ui.ctx().copy_text(c.custom.join(" "));
                        }
                        if ui.small_button("Paste").on_hover_text("Paste seven #RRGGBB colours").clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                        }
                    });
                    let pasted = ui.ctx().input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None }));
                    if let Some(text) = pasted {
                        let hexes: Vec<String> = text.split(|ch: char| ch.is_whitespace() || ch == ',').filter(|h| config::parse_hex(h).is_some()).map(str::to_string).collect();
                        if hexes.len() == 7 {
                            c.custom = hexes;
                            ch = true;
                        }
                    }
                    ch
                });
            }
            if crate::card::skins::is_glass(c) {
                changed |= row(ui, "Glass quality", "Off paints frosted glass. Low and High copy the desktop behind the card to bend it: Low when the card moves and every 5 s, High twice a second. Pulse is hidden from screenshots and screen sharing while glass is on.", |ui| {
                    let mut ch = false;
                    ui.horizontal(|ui| {
                        for q in [config::GlassQuality::Off, config::GlassQuality::Low, config::GlassQuality::High] {
                            ch |= ui.selectable_value(&mut c.glass.quality, q, q.label()).changed();
                        }
                    });
                    ch
                });
                changed |= row(ui, "Refraction", "How far the edges bend what's behind them.", |ui| ui.add(egui::Slider::new(&mut c.glass.refraction, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).changed());
            }
            changed |= row(ui, "Light or dark", "Evening: dark from 7 pm to 7 am.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for (t, l) in [(ThemeChoice::System, "System"), (ThemeChoice::Light, "Light"), (ThemeChoice::Dark, "Dark"), (ThemeChoice::Schedule, "Evening")] {
                        ch |= ui.selectable_value(&mut c.theme, t, l).changed();
                    }
                });
                ch
            });
            changed |= row(ui, "Accent", "The colour of progress and highlights.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for (a, l) in [(config::AccentSource::Skin, "Skin's"), (config::AccentSource::Windows, "Windows"), (config::AccentSource::Custom, "Mine")] {
                        ch |= ui.selectable_value(&mut c.accent_source, a, l).changed();
                    }
                });
                if c.accent_source == config::AccentSource::Custom {
                    ui.horizontal(|ui| {
                        for (hex, name) in [("#D97757", "Claude"), ("#3B82F6", "Blue"), ("#22C55E", "Green"), ("#A855F7", "Violet"), ("#EC4899", "Pink"), ("#F59E0B", "Amber")] {
                            let color = config::parse_hex(hex).map_or(PLAN, |[r, g, b]| Color32::from_rgb(r, g, b));
                            let selected = c.accent.eq_ignore_ascii_case(hex);
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
                            ui.painter().circle_filled(rect.center(), 10.0, color);
                            if selected {
                                ui.painter().circle_stroke(rect.center(), 12.0, Stroke::new(2.0, ui.visuals().text_color()));
                            }
                            if resp.on_hover_text(name).clicked() {
                                c.accent = hex.to_string();
                                ch = true;
                            }
                        }
                        let r = ui.add(egui::TextEdit::singleline(&mut c.accent).hint_text("#RRGGBB").desired_width(80.0));
                        ch |= r.changed() && (c.accent.is_empty() || config::parse_hex(&c.accent).is_some());
                    });
                }
                ch
            });
            changed |= row(ui, "Calm mode", "No motion, softer colours.", |ui| toggle(ui, &mut c.calm).changed());
            changed |= row(ui, "Focus mode", "Only progress and what's happening now; only the needs-you sound.", |ui| toggle(ui, &mut c.focus).changed());
        });
        changed
    }

    fn sounds(&mut self, ui: &mut egui::Ui) -> bool {
        use crate::sound::{play, Event, Pack};
        let mut changed = false;
        let s = &mut self.config.sound;
        section(ui, "Sounds", |ui| {
            changed |= row(ui, "Play sounds", "Made on the fly; no audio files.", |ui| toggle(ui, &mut s.on).changed());
            changed |= row(ui, "Sound set", "", |ui| {
                let mut ch = false;
                egui::ComboBox::from_id_salt("pack").selected_text(s.pack.label()).show_ui(ui, |ui| {
                    for p in Pack::ALL {
                        if ui.selectable_value(&mut s.pack, p, p.label()).changed() {
                            play(p, Event::Finished, s.volume);
                            ch = true;
                        }
                    }
                });
                ch
            });
            changed |= row(ui, "Volume", "", |ui| {
                let r = ui.add(egui::Slider::new(&mut s.volume, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                if r.drag_stopped() {
                    play(s.pack, Event::Finished, s.volume);
                }
                r.changed()
            });
            changed |= row(ui, "Only when I'm elsewhere", "Quiet while the session's own window is in front.", |ui| toggle(ui, &mut s.only_away).changed());
            changed |= row(ui, "Quiet hours", "No sounds between these hours. Same hour twice: off.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    ch |= ui.add(egui::DragValue::new(&mut s.quiet_from).range(0..=23).suffix(":00")).changed();
                    ui.label("to");
                    ch |= ui.add(egui::DragValue::new(&mut s.quiet_to).range(0..=23).suffix(":00")).changed();
                });
                ch
            });
        });
        section(ui, "When", |ui| {
            ui.label(RichText::new("Also quiet in Windows' Do not disturb, during fullscreen games and presentations, and (except needs-you sounds) in Focus mode.").weak().size(11.5));
            for e in Event::ALL {
                changed |= row(ui, e.label(), "", |ui| {
                    let mut on = s.wants(e) || (!s.on && if e.chatty() { s.extra.contains(&e) } else { !s.off.contains(&e) });
                    let mut ch = false;
                    ui.horizontal(|ui| {
                        if toggle(ui, &mut on).changed() {
                            s.set(e, on);
                            ch = true;
                        }
                        if ui.small_button("▶").on_hover_text("Play").clicked() {
                            play(s.pack, e, s.volume.max(0.2));
                        }
                    });
                    ch
                });
            }
        });
        changed
    }

    fn motion(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let m = &mut self.config.motion;
        section(ui, "Animations", |ui| {
            changed |= row(ui, "Amount", "Windows' own \"animation effects\" switch turns them off everywhere.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for (p, l) in [(MotionPreset::Off, "Off"), (MotionPreset::Subtle, "Subtle"), (MotionPreset::Full, "Full"), (MotionPreset::Custom, "Custom")] {
                        ch |= ui.selectable_value(&mut m.preset, p, l).changed();
                    }
                });
                ch
            });
            changed |= row(ui, "Speed", "", |ui| ui.add(egui::Slider::new(&mut m.speed, 0.5..=2.0).custom_formatter(|v, _| format!("{v:.1}×"))).changed());
            if m.preset == MotionPreset::Custom {
                let fx = &mut m.custom;
                for (on, name, about) in [
                    (&mut fx.mascot_walk, "Mascot walks and blinks", "The marker on the progress track."),
                    (&mut fx.celebration, "Celebrate a finished plan", ""),
                    (&mut fx.shimmer, "Shimmer while working", "A light that runs along the progress line."),
                    (&mut fx.odometer, "Rolling clock digits", ""),
                    (&mut fx.row_slide, "New rows slide in", "Activity and plan rows."),
                    (&mut fx.pulse, "Pulse on attention", "Status dots and the attention strip."),
                    (&mut fx.page_slide, "Slide between sessions", ""),
                    (&mut fx.tweens, "Smooth numbers and bars", ""),
                    (&mut fx.appear, "Fade in and glide", "When the card opens or moves aside."),
                ] {
                    changed |= row(ui, name, about, |ui| toggle(ui, on).changed());
                }
            }
        });
        section(ui, "Characters", |ui| {
            changed |= row(ui, "Character", "Who walks the progress track and acts out what Claude is doing.", |ui| {
                let mut ch = false;
                egui::ComboBox::from_id_salt("mascot").selected_text(m.mascot.label()).width(220.0).show_ui(ui, |ui| {
                    for x in Mascot::ALL {
                        ch |= ui.selectable_value(&mut m.mascot, x, x.label()).changed();
                    }
                });
                ch
            });
            changed |= row(ui, "Character size", "Bigger characters make the track row taller.", |ui| ui.add(egui::Slider::new(&mut m.mascot_scale, 0.75..=3.0).step_by(0.25).suffix("×")).changed());
            changed |= row(ui, "Character colour", "", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for (x, l) in [(crate::config::MascotColor::Work, "Colour of the work"), (crate::config::MascotColor::Accent, "Accent"), (crate::config::MascotColor::Fixed, "My colour")] {
                        ch |= ui.selectable_value(&mut m.mascot_color, x, l).changed();
                    }
                    if m.mascot_color == crate::config::MascotColor::Fixed {
                        let mut rgb = crate::config::parse_hex(&m.mascot_fixed).unwrap_or([217, 119, 87]);
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            m.mascot_fixed = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                            ch = true;
                        }
                    }
                });
                ch
            });
            changed |= row(ui, "Subagent sidekicks", "A little character per subagent, each kind in its own colour.", |ui| toggle(ui, &mut m.minions).changed());
            changed |= row(ui, "When a plan finishes", "", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for (x, l) in [(Celebration::Confetti, "Confetti"), (Celebration::Fireworks, "Fireworks"), (Celebration::Sparkle, "Sparkle"), (Celebration::None, "Nothing")] {
                        ch |= ui.selectable_value(&mut m.celebration, x, l).changed();
                    }
                });
                ch
            });
        });
        changed
    }

    fn smart(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let s = &mut self.config.smart;
        section(ui, "Stay out of the way", |ui| {
            changed |= row(ui, "Fullscreen apps", "Games, videos and presentations that fill the screen.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for (f, l) in [(FullscreenMode::Behind, "Go behind"), (FullscreenMode::Hide, "Hide"), (FullscreenMode::Off, "Stay")] {
                        ch |= ui.selectable_value(&mut s.fullscreen, f, l).changed();
                    }
                });
                ch
            });
            changed |= row(ui, "See-through with Ctrl", "Hold Ctrl over the card to see and click what's behind it. Not needed in desktop-widget mode or in a corner.", |ui| toggle(ui, &mut s.see_through).changed());
            changed |= row(ui, "Snap to screen edges", "While you drag the card.", |ui| toggle(ui, &mut s.snap).changed());
        });
        section(ui, "Get your attention", |ui| {
            changed |= row(ui, "Pop over when needed", "Brings the card above everything, even fullscreen apps, when a session needs you.", |ui| toggle(ui, &mut s.pop_over).changed());
            changed |= row(ui, "Respect Do Not Disturb", "No pop-overs while Windows' Do Not Disturb or a presentation is on.", |ui| toggle(ui, &mut s.respect_quiet).changed());
            changed |= row(ui, "Follow the busiest session", "Switch pages to the session that just started working. Picking a page yourself holds it for 10 minutes.", |ui| toggle(ui, &mut s.follow).changed());
            changed |= row(ui, "Jump to a session that needs you", "Shows its request, then goes back to where you were once it's answered.", |ui| {
                let mut ch = false;
                ui.horizontal(|ui| {
                    for j in [crate::config::Jump::Always, crate::config::Jump::UnlessPicked, crate::config::Jump::Never] {
                        ch |= ui.selectable_value(&mut s.jump, j, j.label()).changed();
                    }
                });
                ch
            });
            changed |= row(ui, "Show the request large", "A session that needs you fills the card with what it asks for and a button to answer it.", |ui| toggle(ui, &mut s.attention_view).changed());
            changed |= row(ui, "Show commands and questions", "The command, file or question itself, with anything secret-looking masked. Off shows only the tool's name.", |ui| toggle(ui, &mut s.show_details).changed());
            changed |= row(ui, "Grow to fit questions", "When Claude asks a question with choices, the card grows to show every one, then goes back to its size. Show does the same for any request.", |ui| toggle(ui, &mut s.grow_to_fit).changed());
            changed |= row(ui, "Remind me", "Pops over again after 2 and 5 minutes while a request is still waiting.", |ui| toggle(ui, &mut s.nudge).changed());
        });
        section(ui, "Smart layout", |ui| {
            changed |= row(ui, "Learn from what I pick", "Views you pick and sections you pin move up the order next time. A few dozen numbers, kept on this PC, fading over weeks.", |ui| toggle(ui, &mut s.learn).changed());
            changed |= row(ui, "Reset learning", "Forget everything learned and go back to the built-in order.", |ui| {
                let hit = ui.button("Reset").clicked();
                if hit {
                    // The file goes now (the card may be closed); a running card forgets on the epoch.
                    let _ = std::fs::remove_file(crate::paths::app_dir().join("learn.json"));
                    s.learn_epoch = s.learn_epoch.wrapping_add(1);
                }
                hit
            });
        });
        changed
    }

    fn data(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let snap = self.feed.snap.clone();
        section(ui, "Sessions found now", |ui| {
            let count = |src: Source| snap.sessions.iter().filter(|s| s.source == src).count();
            for (src, name) in [(Source::Terminal, "Terminal"), (Source::Desktop, "Claude desktop app"), (Source::Ide, "Editor extensions")] {
                row(ui, name, "", |ui| {
                    ui.label(RichText::new(count(src).to_string()).strong());
                    false
                });
            }
            ui.label(RichText::new("Pulse reads the session list and transcripts Claude Code keeps in your user folder. Nothing leaves your PC.").weak());
        });
        section(ui, "Plan usage", |ui| {
            changed |= row(ui, "Check usage limits", "Asks Anthropic for your 5-hour and weekly usage every few minutes, using your Claude Code login.", |ui| toggle(ui, &mut self.config.data.usage_polling).changed());
            if !snap.limits_note.is_empty() {
                ui.label(RichText::new(&snap.limits_note).weak());
            }
        });
        section(ui, "Instant alerts for terminal sessions", |ui| {
            ui.label(RichText::new("Optional. Adds a small hook to Claude Code's settings so terminal sessions report permission prompts the moment they happen. A backup of your settings is saved first, and Remove takes the hook out again.").weak());
            let installed = crate::data::hooks::installed();
            ui.horizontal(|ui| {
                let label = if installed { "Remove hook" } else { "Add hook" };
                if ui.button(label).clicked() {
                    self.hook_error = crate::data::hooks::set_installed(!installed).err();
                }
                ui.label(if installed { RichText::new("● Installed").color(Color32::from_rgb(0x4A, 0xDE, 0x80)) } else { RichText::new("Not installed").weak() });
            });
            if let Some(e) = &self.hook_error {
                ui.label(RichText::new(e).color(Color32::from_rgb(0xEF, 0x44, 0x44)));
            }
        });
        section(ui, "Files", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open Pulse's data folder").clicked() {
                    let _ = std::process::Command::new("explorer").arg(crate::paths::app_dir()).spawn();
                }
                if ui.button("Edit config file").clicked() {
                    let _ = std::process::Command::new("notepad.exe").arg(crate::paths::config_path()).spawn();
                }
            });
        });
        changed
    }

    fn about(&mut self, ui: &mut egui::Ui) {
        section(ui, "Pulse for Claude Code", |ui| {
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.label(RichText::new("A live progress card for every Claude Code session on Windows.").weak());
            ui.horizontal(|ui| {
                for (label, url) in [("GitHub", "https://github.com/rafiferdos/claude-code-pulse"), ("Releases", "https://github.com/rafiferdos/claude-code-pulse/releases"), ("Report a problem", "https://github.com/rafiferdos/claude-code-pulse/issues")] {
                    if ui.link(label).clicked() {
                        let _ = std::process::Command::new("explorer").arg(url).spawn();
                    }
                }
            });
        });
        section(ui, "Credits", |ui| {
            ui.label(RichText::new("Built on Claude Code Taskbar Expanded and Claude Code Usage Monitor by Code Zeno (MIT). Icons by Lucide. Not affiliated with Anthropic.").weak());
        });
    }
}

/// An on/off switch, like Windows' own.
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(40.0, 20.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let v = ui.visuals();
    let r = rect.height() / 2.0;
    let fill = if *on { PLAN } else { v.widgets.inactive.bg_fill };
    let stroke = if *on { Stroke::NONE } else { Stroke::new(1.0, v.text_color().gamma_multiply(if resp.hovered() { 0.9 } else { 0.6 })) };
    ui.painter().rect(rect, CornerRadius::same(10), fill, stroke, egui::StrokeKind::Inside);
    let x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), r - 5.0 + t, if *on { Color32::WHITE } else { v.text_color() });
    resp
}

/// A titled group of settings rows.
fn section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong().size(14.0));
    ui.add_space(2.0);
    egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        body(ui);
    });
    ui.add_space(10.0);
}

/// Label and description on the left, the control on the right.
fn row(ui: &mut egui::Ui, name: &str, about: &str, control: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 340.0).max(220.0));
            ui.label(RichText::new(name).size(13.0));
            if !about.is_empty() {
                ui.label(RichText::new(about).weak().size(11.5));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = control(ui);
        });
    });
    ui.add_space(4.0);
    changed
}

impl eframe::App for Settings {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.style(&ctx);
        if let Some(next) = self.watch.poll() {
            self.config = next;
            self.dark = None;
        }
        self.feed.poll();
        if self.last_status.elapsed() > Duration::from_secs(1) {
            self.last_status = Instant::now();
            self.hotkey_errors = std::fs::read(crate::paths::app_dir().join("hotkeys-status.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        }
        let mut changed = false;
        egui::Panel::left("nav").resizable(false).exact_size(190.0).frame(egui::Frame::new().fill(ui.visuals().faint_bg_color).inner_margin(Margin::same(12))).show(ui, |ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Pulse").strong().size(18.0));
            ui.label(RichText::new("for Claude Code").weak());
            ui.add_space(14.0);
            for p in Page::ALL {
                let selected = self.page == p;
                let r = ui.add_sized([166.0, 30.0], egui::Button::selectable(selected, p.label()));
                if r.clicked() {
                    self.page = p;
                }
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::same(18))).show(ui, |ui| {
            if self.page == Page::Layout {
                changed |= self.editor.show(ui, &mut self.config);
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(820.0);
                ui.label(RichText::new(self.page.label()).strong().size(22.0));
                ui.add_space(8.0);
                changed |= match self.page {
                    Page::General => self.general(ui),
                    Page::Card => self.card(ui),
                    Page::Motion => self.motion(ui),
                    Page::Sounds => self.sounds(ui),
                    Page::Smart => self.smart(ui),
                    Page::Data => self.data(ui),
                    Page::About => {
                        self.about(ui);
                        false
                    }
                    Page::Layout => false,
                };
            });
        });
        if changed {
            self.config.layouts.repair();
            self.save();
            self.dark = None;
        }
        crate::card::hit::commit(ctx.pixels_per_point());
        ctx.request_repaint_after(Duration::from_millis(if self.page == Page::Layout { 33 } else { 500 }));
    }
}
