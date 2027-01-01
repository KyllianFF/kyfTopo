//! La barre d'un câble que l'on regarde seulement : ses deux bouts et son type, en texte. Seule la liste d'un faisceau s'y ouvre.

use super::{CableBar, End, NAME, PORT, ROWS, list_button, moves_keyboard, tail};
use crate::theme::{Palette, TEXT, regular, shadow, strong};
use crate::widgets::{GAP, HEIGHT, ISLAND_PAD, RULE, bound, panel_frame, rule, strip};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, EventFilter, Galley, Id, Key, Modifiers, PointerButton, Pos2, Rect, Response, Sense, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::model::Link;
use kyf_app::session::Session;
use kyf_app::texts;
use std::sync::Arc;

/// La marge de chaque côté d'un texte.
const SIDE: f32 = 7.0;
/// De combien un nom trop long se raccourcit à chaque essai.
const STEP: f32 = 6.0;

/// Un texte de la barre.
struct Said {
    galley: Arc<Galley>,
    /// En entier, pour le lecteur d'écran, et en bulle s'il est coupé.
    whole: String,
}

impl Said {
    fn new(ui: &Ui, palette: &Palette, parts: &[(&str, bool)], whole: String) -> Self {
        let mut job = LayoutJob::default();
        for (text, is_main) in parts {
            let (font, color) = if *is_main {
                (strong(TEXT), palette.ink)
            } else {
                (regular(TEXT), palette.second)
            };
            job.append(text, 0.0, TextFormat::simple(font, color));
        }
        Self {
            galley: ui.painter().layout_job(job),
            whole,
        }
    }

    fn width(&self) -> f32 {
        self.galley.size().x.ceil() + 2.0 * SIDE
    }

    fn show(&self, ui: &mut Ui, palette: &Palette) {
        let (place, label) = ui.allocate_exact_size(vec2(self.width(), HEIGHT), Sense::hover());
        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &self.whole));
        let top = place.center().y - self.galley.size().y / 2.0;
        let at = pos2(place.left() + SIDE, top);
        ui.painter().galley(at, Arc::clone(&self.galley), palette.ink);
        if self.galley.text() != self.whole {
            label.on_hover_text(&self.whole);
        }
    }
}

/// « SW-Core 1/5 — SW-Etage2 1/25 », dans cette largeur : les ports d'abord, les noms finissent par des points.
fn ends(ui: &Ui, palette: &Palette, session: &Session, link: &Link, room: f32) -> Said {
    let ends = [&link.a, &link.b].map(|end| End::new(session.document(), end));
    let wide = |text: &str, is_main: bool| {
        let said = Said::new(ui, palette, &[(text, is_main)], String::new());
        said.galley.size().x
    };
    let ports = [0, 1].map(|rank: usize| tail(ends[rank].port, |text| wide(text, true) <= PORT.1));
    let whole = ends.each_ref().map(|end| format!("{} {}", end.device, end.port));
    let whole = whole.join(" — ");
    let mut most = NAME.1;
    loop {
        let names = ends
            .each_ref()
            .map(|end| head(end.device, |text| wide(text, false) <= most));
        let parts = [
            (&*names[0], false),
            (" ", false),
            (&*ports[0], true),
            (" — ", false),
            (&*names[1], false),
            (" ", false),
            (&*ports[1], true),
        ];
        let said = Said::new(ui, palette, &parts, whole.clone());
        if said.width() <= room || most <= NAME.0 {
            return said;
        }
        most -= STEP;
    }
}

/// Ce texte, s'il a sa place. Trop long, il perd sa fin.
fn head(text: &str, fits: impl Fn(&str) -> bool) -> String {
    let (mut shown, mut left) = (text.to_owned(), text.chars());
    while !fits(&shown) && left.next_back().is_some() {
        shown = format!("{}…", left.as_str());
    }
    shown
}

impl CableBar {
    /// La pose comme l'autre. `medium` : le type écrit.
    pub(super) fn read(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (links, medium): (&[&Link], &str),
        (corner, free, inside): (Pos2, Rect, kyf_scene::Rect),
    ) {
        let Some(first) = links.first() else {
            return;
        };
        let around = 2.0 * ISLAND_PAD;
        let kind = Said::new(ui, palette, &[(medium, true)], medium.to_owned());
        let bundle = (links.len() > 1).then(|| texts::cables(links.len()));
        // Une rangée, les noms entiers ; sinon deux, les noms coupés s'il le faut.
        let mut ways: Vec<_> = [(false, f32::INFINITY), (true, free.width() - around)]
            .into_iter()
            .map(|(is_double, room)| {
                let said = bundle.is_none().then(|| ends(ui, palette, session, first, room));
                let left = match (&said, &bundle) {
                    (Some(said), _) => said.width(),
                    (None, Some(name)) => list_button(name).needs(ui),
                    (None, None) => 0.0,
                };
                let size = if is_double {
                    vec2(left.max(kind.width()) + around, around + 2.0 * HEIGHT + ROWS)
                } else {
                    vec2(left + kind.width() + RULE + 2.0 * GAP + around, around + HEIGHT)
                };
                (said, is_double, size)
            })
            .collect();
        let ids: Vec<_> = links.iter().map(|link| &link.id).collect();
        let point = |size: egui::Vec2| kyf_scene::Point::new(f64::from(size.x), f64::from(size.y));
        let sizes: Vec<_> = ways.iter().map(|(_, _, size)| point(*size)).collect();
        let Some((at, rank)) = self.near.find(session, &ids, &sizes, &inside) else {
            return;
        };
        let (said, is_double, size) = ways.swap_remove(rank);
        let at = corner + vec2(at.x as f32, at.y as f32);
        let place = Rect::from_min_size(at, size);
        self.place = Some(place);
        self.is_quiet &= !ui.input(|input| input.events.iter().any(moves_keyboard));
        // Le schéma vient de se figer : le clavier était sur un port de la liste.
        let focused = ui.memory(|memory| memory.focused());
        let falls_back = focused.is_some_and(|id| self.list.holds(id));
        self.ports.clear();
        egui::Area::new(Id::unique("Câble choisi"))
            .accessible_name("Câble choisi")
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let mut plugs = |ui: &mut Ui| match (&said, &bundle) {
                    (Some(said), _) => said.show(ui, palette),
                    (None, Some(name)) => {
                        let is_open = self.list.is_open();
                        let button = list_button(name).open(is_open).expands(is_open);
                        let button = button.rings(!self.is_quiet).show(ui, palette);
                        if button.clicked() {
                            self.list
                                .toggle(links, !button.clicked_by(PointerButton::Primary));
                        }
                        if falls_back {
                            button.request_focus();
                        }
                        self.list.scroll(walk(ui, &button, is_open));
                        self.ports.push(button.id);
                    }
                    (None, None) => {}
                };
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    if is_double {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.vertical(|ui| {
                            strip(ui, &mut plugs);
                            let line = vec2(size.x - around, ROWS);
                            let (line, _) = ui.allocate_exact_size(line, Sense::hover());
                            let line = Rect::from_center_size(line.center(), vec2(line.width(), 1.0));
                            ui.painter().rect_filled(line, 0, palette.rule);
                            strip(ui, |ui| kind.show(ui, palette));
                        });
                    } else {
                        strip(ui, |ui| {
                            plugs(ui);
                            rule(ui, palette);
                            kind.show(ui, palette);
                        });
                    }
                });
                bound(ui);
            });
        if self.list.is_open() {
            let places = (corner, free, place);
            self.list
                .show(ui, palette, (session, links), places, !self.is_quiet);
        }
    }
}

/// De combien de lignes les flèches font défiler la liste, depuis son bouton.
fn walk(ui: &Ui, button: &Response, is_open: bool) -> f32 {
    if !is_open || !button.has_focus() {
        return 0.0;
    }
    let filter = EventFilter {
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(button.id, filter));
    let count = |key| ui.input_mut(|input| input.count_and_consume_key(Modifiers::NONE, key)) as f32;
    count(Key::ArrowUp) - count(Key::ArrowDown)
}
