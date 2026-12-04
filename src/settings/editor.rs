//! The layout editor: pick what each card size shows, with a live preview of
//! the real card drawn from made-up sessions.

use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2};

use crate::card::anim::Motion;
use crate::card::render::{self, View};
use crate::card::theme::{Tokens, PLAN};
use crate::card::widgets::Draw;
use crate::config::{self, Config};
use crate::data::Snapshot;
use crate::layout::catalog::info;
use crate::layout::model::{presets, Cell, Comp, Height, ProgressStyle, Row, TierId, TierLayout, TierSet};

pub struct Editor {
    /// Editing the layouts for a running session (else for no session).
    pub live: bool,
    pub tier: TierId,
    motion: Motion,
    born: Instant,
    last: Instant,
    snap: Option<(Snapshot, Snapshot, Instant)>,
    /// A layout pasted in to import, and what happened to the last try.
    import: String,
    import_note: String,
}

impl Default for Editor {
    fn default() -> Self {
        Self { live: true, tier: TierId::Medium, motion: Motion::default(), born: Instant::now(), last: Instant::now(), snap: None, import: String::new(), import_note: String::new() }
    }
}

enum Act {
    RowUp(usize),
    RowDown(usize),
    RowDelete(usize),
    RowAdd,
    CellAdd(usize),
    CellDelete(usize, usize),
    ItemAdd(usize, usize),
    ItemDelete(usize, usize, usize),
}

fn comp_name(c: Comp) -> &'static str {
    info(c).name
}

/// A size that lands in `tier` for this set's thresholds.
fn preview_size(set: &TierSet, tier: TierId) -> [f32; 2] {
    let i = tier.index();
    let low = if i == 0 { [260.0, 100.0] } else { set.thresholds[i - 1] };
    let sample = tier.sample_size();
    let size = [sample[0].max(low[0]), sample[1].max(low[1])];
    if set.tier(size) == tier { size } else { low }
}

impl Editor {
    pub fn show(&mut self, ui: &mut egui::Ui, config: &mut Config) -> bool {
        let mut changed = false;
        // Which set and size.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Layout").strong().size(22.0));
            ui.add_space(16.0);
            ui.selectable_value(&mut self.live, true, "While a session runs");
            ui.selectable_value(&mut self.live, false, "When nothing runs");
            ui.add_space(16.0);
            for t in TierId::ALL {
                ui.selectable_value(&mut self.tier, t, t.label());
            }
        });
        ui.label(RichText::new("The card picks a size from its window, so each size has its own layout. Changes show on the card right away.").weak());
        if self.live {
            ui.horizontal(|ui| {
                ui.label("While a session runs, show");
                changed |= ui.selectable_value(&mut config.layout_mode, config::LayoutMode::Auto, "Auto").on_hover_text("Picks components from what the session is doing: the plan when there is one, subagents when several run, errors when calls fail").changed();
                changed |= ui.selectable_value(&mut config.layout_mode, config::LayoutMode::Custom, "My layout").on_hover_text("Exactly the layout below").changed();
            });
            if config.layout_mode == config::LayoutMode::Auto {
                ui.label(RichText::new("Auto is on: the preview shows what it picks now. Choosing a preset or editing below switches to your layout.").weak().size(11.5));
            }
        }
        ui.add_space(6.0);

        let live = self.live;
        let tier = self.tier;
        let mut controls_width = 470.0;
        if ui.available_width() < 1000.0 {
            controls_width = 400.0;
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(controls_width);
                egui::ScrollArea::vertical().id_salt("layout-controls").auto_shrink([false, false]).show(ui, |ui| {
                    let set = if live { &mut config.layouts.live } else { &mut config.layouts.idle };
                    let mut edited = controls(ui, set, tier, live);
                    egui::CollapsingHeader::new("Share a layout").id_salt("share").show(ui, |ui| {
                        ui.label(RichText::new("Copies all four sizes as text you can send or keep. Paste one here to use it.").weak().size(11.5));
                        if ui.button("Copy this layout").clicked() {
                            ui.ctx().copy_text(serde_json::to_string_pretty(&*set).unwrap_or_default());
                            self.import_note = "Copied.".into();
                        }
                        ui.add(egui::TextEdit::multiline(&mut self.import).hint_text("Paste a layout here").desired_rows(3).desired_width(f32::INFINITY));
                        if ui.add_enabled(!self.import.trim().is_empty(), egui::Button::new("Use the pasted layout")).clicked() {
                            match serde_json::from_str::<TierSet>(self.import.trim()) {
                                Ok(mut layout) => {
                                    let mut check = crate::layout::model::Layouts { live: layout.clone(), idle: layout.clone() };
                                    check.repair();
                                    layout = check.live;
                                    *set = layout;
                                    edited = true;
                                    self.import.clear();
                                    self.import_note = "Layout imported.".into();
                                }
                                Err(e) => self.import_note = format!("That isn't a Pulse layout ({e})."),
                            }
                        }
                        if !self.import_note.is_empty() {
                            ui.label(RichText::new(&self.import_note).weak());
                        }
                    });
                    if edited && live {
                        config.layout_mode = config::LayoutMode::Custom;
                    }
                    changed |= edited;
                });
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                self.preview(ui, config);
            });
        });
        changed
    }

    fn preview(&mut self, ui: &mut egui::Ui, config: &Config) {
        let refresh = self.snap.as_ref().is_none_or(|(_, _, at)| at.elapsed().as_secs() >= 1);
        if refresh {
            self.snap = Some((crate::data::demo::snapshot(), crate::data::demo::idle_snapshot(), Instant::now()));
        }
        let (live_snap, idle_snap, _) = self.snap.as_ref().unwrap();
        let snap = if self.live { live_snap } else { idle_snap };
        let set = if self.live { &config.layouts.live } else { &config.layouts.idle };
        let size = preview_size(set, self.tier);
        ui.label(RichText::new(format!("Preview · {} · {:.0} × {:.0}", self.tier.label(), size[0], size[1])).weak());
        // Drawn at real size on its own layer, scaled to fit the space.
        let avail = ui.available_size();
        let fit = (avail.x / size[0]).min((avail.y - 8.0) / size[1]).clamp(0.3, 1.0);
        let (outer, _) = ui.allocate_exact_size(Vec2::new(size[0], size[1]) * fit, egui::Sense::hover());
        let ctx = ui.ctx().clone();
        let area_id = egui::Id::new("layout-preview-layer");
        ctx.set_transform_layer(egui::LayerId::new(egui::Order::Middle, area_id), egui::emath::TSTransform::new(outer.min.to_vec2(), fit));
        let dark = match config.card.theme {
            config::ThemeChoice::Light => false,
            config::ThemeChoice::Dark => true,
            config::ThemeChoice::System => crate::win::system_dark(),
        };
        let now = self.born.elapsed().as_secs_f32();
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        self.motion.fx = config.motion.effects();
        self.motion.frame(now, dt * config.motion.speed, config.motion.preset != config::MotionPreset::Off && crate::card::anim::motion_allowed());
        let accent = config::parse_hex(&config.card.accent).map_or(PLAN, |[r, g, b]| Color32::from_rgb(r, g, b));
        let tier = self.tier;
        let session = if self.live { snap.sessions.iter().find(|s| s.id == "demo-1") } else { None };
        let layout = match session {
            Some(sess) if config.layout_mode == config::LayoutMode::Auto => crate::layout::auto::live(sess, tier),
            _ => set.get(self.tier).clone(),
        };
        let motion = &mut self.motion;
        egui::Area::new(area_id).order(egui::Order::Middle).fixed_pos(Pos2::ZERO).constrain(false).interactable(false).show(&ctx, |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(size[0], size[1]));
            ui.set_min_size(rect.size());
            let t = Tokens::new(dark);
            let p = ui.painter_at(rect.expand(2.0));
            p.rect_filled(rect, CornerRadius::same(8), t.surface);
            p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, if dark { Color32::from_rgb(0x44, 0x40, 0x3C) } else { Color32::from_rgb(0xD6, 0xD3, 0xD1) }), egui::StrokeKind::Outside);
            let view = View { snap, session, tier, layout: &layout, mascot: config.motion.mascot, cheer: None, mascot_scale: config.motion.mascot_scale, mascot_tint: crate::card::mascot_tint(config, crate::card::theme::PLAN), minions: config.motion.minions, attention: config.smart.attention_view, expanded: false, details: config.smart.show_details };
            let mut d = Draw { ui, p: ui.painter_at(rect), t, m: motion, accent, preview: true, mascot: config.motion.mascot };
            render::page(&mut d, rect, &view, 0.0);
            d.m.sweep();
        });
    }
}

fn header_controls(ui: &mut egui::Ui, layout: &mut TierLayout) -> bool {
    let mut changed = false;
    let h = &mut layout.header;
    ui.horizontal(|ui| {
        ui.label("Progress");
        egui::ComboBox::from_id_salt("progress-style").selected_text(h.progress.label()).width(170.0).show_ui(ui, |ui| {
            for s in ProgressStyle::ALL {
                changed |= ui.selectable_value(&mut h.progress, s, s.label()).changed();
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        changed |= ui.checkbox(&mut h.kicker, "Status line").changed();
        changed |= ui.checkbox(&mut h.title, "Title").changed();
        changed |= ui.checkbox(&mut h.now_line, "What it's doing").changed();
        changed |= ui.checkbox(&mut h.clock, "Clock").changed();
    });
    ui.label(RichText::new("Turn everything off to remove the header entirely; a hidden progress style removes that row.").weak().size(11.5));
    changed
}

fn height_control(ui: &mut egui::Ui, height: &mut Height, id: usize) -> bool {
    let mut changed = false;
    let label = match height {
        Height::Auto => "Fit content",
        Height::Fill(_) => "Fill space",
        Height::Px(_) => "Fixed",
    };
    egui::ComboBox::from_id_salt(("row-height", id)).selected_text(label).width(100.0).show_ui(ui, |ui| {
        changed |= ui.selectable_label(matches!(height, Height::Auto), "Fit content").clicked().then(|| *height = Height::Auto).is_some();
        changed |= ui.selectable_label(matches!(height, Height::Fill(_)), "Fill space").clicked().then(|| *height = Height::Fill(1.0)).is_some();
        changed |= ui.selectable_label(matches!(height, Height::Px(_)), "Fixed").clicked().then(|| *height = Height::Px(120.0)).is_some();
    });
    match height {
        Height::Fill(w) => changed |= ui.add(egui::DragValue::new(w).range(0.2..=5.0).speed(0.05).prefix("× ")).changed(),
        Height::Px(px) => changed |= ui.add(egui::DragValue::new(px).range(24.0..=600.0).speed(1.0).suffix(" pt")).changed(),
        Height::Auto => {}
    }
    changed
}

fn controls(ui: &mut egui::Ui, set: &mut TierSet, tier: TierId, live: bool) -> bool {
    let mut changed = false;
    let pick: Vec<Comp> = Comp::all().filter(|c| live || info(*c).anytime).collect();
    let card = |ui: &mut egui::Ui, title: &str, body: &mut dyn FnMut(&mut egui::Ui)| {
        ui.label(RichText::new(title).strong());
        egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
        ui.add_space(8.0);
    };

    card(ui, "Start from", &mut |ui| {
        ui.horizontal_wrapped(|ui| {
            if live {
                for name in presets::NAMES {
                    if ui.button(name).on_hover_text(format!("{}. Replaces all four sizes.", presets::about(name))).clicked() {
                        if let Some(p) = presets::by_name(name) {
                            *set = p;
                            changed = true;
                        }
                    }
                }
            } else if ui.button("Default").clicked() {
                *set = presets::idle_default();
                changed = true;
            }
            if ui.button(format!("Reset {}", tier.label())).clicked() {
                let base = if live { presets::live_default() } else { presets::idle_default() };
                set.tiers[tier.index()] = base.tiers[tier.index()].clone();
                changed = true;
            }
        });
    });

    let layout = &mut set.tiers[tier.index()];
    card(ui, "Header", &mut |ui| changed |= header_controls(ui, layout));

    let mut acts: Vec<Act> = Vec::new();
    let rows_len = layout.rows.len();
    card(ui, "Rows", &mut |ui| {
        if layout.rows.is_empty() {
            ui.label(RichText::new("No rows: the card shows only the header.").weak());
        }
        for (ri, row) in layout.rows.iter_mut().enumerate() {
            egui::Frame::new().stroke(Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Row {}", ri + 1)).strong());
                    changed |= height_control(ui, &mut row.height, ri);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✕").on_hover_text("Remove row").clicked() {
                            acts.push(Act::RowDelete(ri));
                        }
                        if ui.add_enabled(ri + 1 < rows_len, egui::Button::new("↓").small()).on_hover_text("Move down").clicked() {
                            acts.push(Act::RowDown(ri));
                        }
                        if ui.add_enabled(ri > 0, egui::Button::new("↑").small()).on_hover_text("Move up").clicked() {
                            acts.push(Act::RowUp(ri));
                        }
                    });
                });
                for (ci, cell) in row.cells.iter_mut().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("Column {}", ci + 1)).weak());
                        for (ii, item) in cell.items.iter_mut().enumerate() {
                            egui::ComboBox::from_id_salt(("item", ri, ci, ii)).selected_text(comp_name(*item)).width(130.0).show_ui(ui, |ui| {
                                for c in &pick {
                                    changed |= ui.selectable_value(item, *c, comp_name(*c)).on_hover_text(info(*c).about).changed();
                                }
                            });
                            if ui.small_button("−").on_hover_text("Remove from this column").clicked() {
                                acts.push(Act::ItemDelete(ri, ci, ii));
                            }
                        }
                        if ui.small_button("+").on_hover_text("Stack another component in this column").clicked() {
                            acts.push(Act::ItemAdd(ri, ci));
                        }
                    });
                    ui.horizontal(|ui| {
                        changed |= ui.add(egui::Slider::new(&mut cell.weight, 0.3..=3.0).text("width")).changed();
                        changed |= ui.checkbox(&mut cell.framed, "Panel").on_hover_text("Draw a titled panel around it").changed();
                        if ui.small_button("Remove column").clicked() {
                            acts.push(Act::CellDelete(ri, ci));
                        }
                    });
                    ui.add_space(2.0);
                }
                if ui.button("+ Column").clicked() {
                    acts.push(Act::CellAdd(ri));
                }
            });
            ui.add_space(6.0);
        }
        if ui.button("+ Row").clicked() {
            acts.push(Act::RowAdd);
        }
    });

    let default_comp = if live { Comp::Activity } else { Comp::Today };
    for act in acts {
        changed = true;
        let rows = &mut layout.rows;
        match act {
            Act::RowUp(i) => rows.swap(i, i - 1),
            Act::RowDown(i) => rows.swap(i, i + 1),
            Act::RowDelete(i) => {
                rows.remove(i);
            }
            Act::RowAdd => rows.push(Row::new(Height::Auto, vec![Cell::one(default_comp, 1.0, true)])),
            Act::CellAdd(r) => rows[r].cells.push(Cell::one(default_comp, 1.0, true)),
            Act::CellDelete(r, c) => {
                rows[r].cells.remove(c);
                if rows[r].cells.is_empty() {
                    rows.remove(r);
                }
            }
            Act::ItemAdd(r, c) => rows[r].cells[c].items.push(default_comp),
            Act::ItemDelete(r, c, i) => {
                rows[r].cells[c].items.remove(i);
                if rows[r].cells[c].items.is_empty() {
                    rows[r].cells.remove(c);
                    if rows[r].cells.is_empty() {
                        rows.remove(r);
                    }
                }
            }
        }
    }

    card(ui, "Size steps", &mut |ui| {
        ui.label(RichText::new("The smallest window (width × height) for each size.").weak().size(11.5));
        for (i, name) in ["Small", "Medium", "Large"].iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{name} from"));
                changed |= ui.add(egui::DragValue::new(&mut set.thresholds[i][0]).range(200.0..=2000.0).speed(2.0)).changed();
                ui.label("×");
                changed |= ui.add(egui::DragValue::new(&mut set.thresholds[i][1]).range(80.0..=1400.0).speed(2.0)).changed();
            });
        }
    });
    changed
}
