//! La liste des ports d'un faisceau (planche 2F) : une ligne par câble, un bouton par bout.

use super::{ARROW, Change, walk};
use crate::bar::menu_frame;
use crate::plug::places;
use crate::theme::{Palette, TEXT, strong};
use crate::widgets::{Button, Glyph, HEIGHT, Look, bound, clip_node, scroll_edge, scroll_style, written};
use eframe::egui::{
    self, Color32, Id, PointerButton, Pos2, Rect, ScrollArea, Sense, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use kyf_app::Side;
use kyf_app::model::{Document, Link, ObjectId};
use kyf_app::session::Session;
use kyf_app::texts;

/// Le nom de la liste, et la bulle du bouton qui l'ouvre.
pub const LIST: &str = "Les ports du faisceau";

/// La largeur d'un bouton, au moins et au plus, et l'écart entre deux lignes.
const PORT: (f32, f32) = (78.0, 190.0);
const ROWS: f32 = 4.0;
/// La ligne des noms d'équipements.
const HEAD: f32 = 26.0;
/// Les marges de la liste, celle du cadre du clavier autour de ses boutons, son écart avec la barre, et la largeur de ce qui la fait
/// défiler.
const PAD: f32 = 5.0;
const RING: f32 = 3.0;
const AWAY: f32 = 3.0;
const BAR: f32 = 6.0;

/// Un bout d'un câble du faisceau.
type Stop = (ObjectId, Side);

/// La liste. Elle se ferme quand d'autres câbles sont choisis.
#[derive(Default)]
pub struct List {
    /// Les câbles pour lesquels elle est ouverte. Aucun : elle est fermée.
    links: Vec<ObjectId>,
    /// Le bouton qui doit recevoir le clavier. `None` dedans : le premier.
    wants: Option<Option<Stop>>,
    /// Ses boutons, à la dernière image.
    ids: Vec<Id>,
    /// De combien la faire défiler : voir [`List::scroll`].
    moves: f32,
}

/// Une ligne : le câble, et ce que disent ses deux boutons.
struct Row<'a> {
    link: &'a ObjectId,
    ends: [(Side, String, String); 2],
}

impl List {
    pub fn is_open(&self) -> bool {
        !self.links.is_empty()
    }

    /// L'ouvre pour ces câbles, ou la ferme. `by_key` : le clavier y va.
    pub fn toggle(&mut self, links: &[&Link], by_key: bool) {
        if self.is_open() {
            self.close();
            return;
        }
        self.links = links.iter().map(|link| link.id.clone()).collect();
        self.wants = by_key.then_some(None);
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// La ferme si d'autres objets sont choisis. Sa barre peut ne plus se voir un instant, le temps que le tracé se refasse.
    pub fn keep_for(&mut self, chosen: &[ObjectId]) {
        if self.links.len() != chosen.len() || !self.links.iter().all(|link| chosen.contains(link)) {
            self.close();
        }
    }

    /// Vrai si cet objet d'egui est l'un de ses boutons.
    pub fn holds(&self, id: Id) -> bool {
        self.ids.contains(&id)
    }

    /// Au clavier, les flèches de son bouton la font défiler quand ses ports se lisent seulement : ils ne s'atteignent pas.
    pub fn scroll(&mut self, rows: f32) {
        self.moves += rows * (HEIGHT + ROWS);
    }

    /// Rend le clavier au bouton de ce bout. Faux si elle est fermée, ou s'il n'y est pas.
    pub fn take_keyboard(&mut self, link: &ObjectId, side: Side) -> bool {
        let is_here = self.links.contains(link);
        if is_here {
            self.wants = Some(Some((link.clone(), side)));
        }
        is_here
    }

    /// La pose contre la barre, sans cacher les équipements du faisceau s'il y a une autre place. `free` : ce que les barres laissent du
    /// plan. Rend le bout dont les ports sont demandés, et vrai si c'est au clavier.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        (session, links): (&Session, &[&Link]),
        (corner, free, bar): (Pos2, Rect, Rect),
        rings: bool,
    ) -> Option<(Change, bool)> {
        let first = links.first()?;
        let document = session.document();
        // Un port que l'on ne change pas est un texte.
        let reads = !session.changes();
        if reads {
            self.wants = None;
        }
        let needs = |spoken: &str, port: &str| {
            if reads {
                let port = ui
                    .painter()
                    .layout_no_wrap(port.to_owned(), strong(TEXT), Color32::PLACEHOLDER);
                port.size().x.ceil() + 4.0
            } else {
                button(spoken, port).needs(ui)
            }
        };
        let devices = [&first.a.device, &first.b.device];
        let names = devices.map(|id| document.device(id).map_or("", |device| &*device.name));
        let names = names.map(texts::named);
        let most = (free.width() - 2.0 * (PAD + RING + 1.0) - ARROW - BAR - 6.0) / 2.0;
        let most = most.clamp(0.0, PORT.1);
        let mut rows: Vec<Row<'_>> = links.iter().map(|link| row(document, link, devices[0])).collect();
        // Chaque colonne a la largeur de ce qu'elle a de plus long.
        let widths = [0, 1].map(|rank| {
            let ends = rows.iter().map(|row| &row.ends[rank]);
            let ports = ends.map(|(_, spoken, port)| needs(spoken, port));
            let name =
                ui.painter()
                    .layout_no_wrap(names[rank].to_owned(), strong(TEXT), Color32::PLACEHOLDER);
            let widest = ports.fold(name.size().x.ceil() + 4.0, f32::max);
            widest.clamp(PORT.0.min(most), most)
        });
        for row in &mut rows {
            for ((_, spoken, port), width) in row.ends.iter_mut().zip(widths) {
                *port = super::tail(port, |text| needs(spoken, text) <= width);
            }
        }
        let tall = rows.len() as f32 * (HEIGHT + ROWS) - ROWS + 2.0 * RING;
        let around = 2.0 * PAD + 2.0 + HEAD;
        let room = [free.bottom() - bar.bottom(), bar.top() - free.top()].map(|room| room - AWAY);
        let height = tall.min(room[0].max(room[1]) - around).max(HEIGHT + 2.0 * RING);
        let scrolls = height < tall;
        let wide = widths[0] + ARROW + widths[1] + 2.0 * RING;
        let more = if scrolls { BAR + 6.0 } else { 0.0 };
        let size = vec2(wide + more + 2.0 * PAD + 2.0, height + around);
        let hidden = devices.into_iter().filter_map(|id| places(session, id, corner));
        let hidden: Vec<Rect> = hidden
            .flat_map(|(icon, text)| [Some(icon), text])
            .flatten()
            .collect();
        let at = spot(size, bar, free, &hidden).round();

        let mut asked = None;
        self.ids.clear();
        egui::Area::new(Id::unique(LIST))
            .accessible_name(LIST)
            .role(Role::Dialog)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                menu_frame(palette).inner_margin(PAD).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    // Une zone qui défile prendrait toute la largeur de la fenêtre.
                    ui.set_max_width(wide + more);
                    let (head, _) = ui.allocate_exact_size(vec2(wide + more, HEAD), Sense::hover());
                    for (rank, left) in [(0, RING), (1, RING + widths[0] + ARROW)] {
                        let place =
                            Rect::from_min_size(head.min + vec2(left, 0.0), vec2(widths[rank], HEAD - ROWS));
                        let name = ui.interact(place, ui.scope_id().with(("nom", rank)), Sense::hover());
                        name.widget_info(|| WidgetInfo::labeled(Role::Label, true, names[rank]));
                        // L'arrondi ne coupe pas un nom qui a sa place.
                        let room = place.size() - vec2(1.0, 0.0);
                        let at = place.min + vec2(2.0, 0.0);
                        written(ui, names[rank], strong(TEXT), palette.ink, at, room);
                    }
                    scroll_style(ui, palette, BAR);
                    let area = ScrollArea::vertical()
                        .id_salt(LIST)
                        .max_height(height)
                        .min_scrolled_height(height)
                        .auto_shrink(false)
                        .content_margin(RING);
                    let shown = area.show(ui, |ui| {
                        ui.set_width(wide - 2.0 * RING);
                        ui.spacing_mut().item_spacing.y = ROWS;
                        let moves = std::mem::take(&mut self.moves);
                        if moves != 0.0 {
                            ui.scroll_with_delta(vec2(0.0, moves));
                        }
                        let mut stops = Vec::new();
                        for row in &rows {
                            ui.horizontal(|ui| {
                                for (rank, (side, spoken, port)) in row.ends.iter().enumerate() {
                                    if rank == 1 {
                                        let (place, _) =
                                            ui.allocate_exact_size(vec2(ARROW, HEIGHT), Sense::hover());
                                        let center = place.center();
                                        Glyph::Both.paint_in(ui.painter(), center, 14.0, palette.second);
                                    }
                                    if reads {
                                        said(ui, palette, (spoken, port), widths[rank]);
                                        continue;
                                    }
                                    let button = button(spoken, port).width(widths[rank]).rings(rings);
                                    let button = button.show(ui, palette);
                                    clip_node(ui, &button);
                                    if button.gained_focus() {
                                        button.scroll_to_me(None);
                                    }
                                    if button.clicked() {
                                        let change = Change::Port(row.link.clone(), *side);
                                        let by_key = !button.clicked_by(PointerButton::Primary);
                                        asked = Some((change, by_key));
                                    }
                                    let is_wanted = self.wants.as_ref().is_some_and(|wanted| {
                                        wanted
                                            .as_ref()
                                            .is_none_or(|(link, own)| link == row.link && own == side)
                                    });
                                    if is_wanted && !ui.is_sizing_pass() {
                                        self.wants = None;
                                        button.request_focus();
                                        button.scroll_to_me(None);
                                    }
                                    stops.push(button);
                                }
                            });
                        }
                        self.ids.extend(stops.iter().map(|stop| stop.id));
                        if let Some(stop) = walk(ui, &stops, 2) {
                            stop.scroll_to_me(None);
                        }
                    });
                    scroll_edge(ui, palette, &shown);
                });
                bound(ui);
            });
        if self.wants.is_some() {
            ui.ctx().request_repaint();
        }
        asked
    }
}

/// Un port qui se lit : son texte, à la place du bouton.
fn said(ui: &mut Ui, palette: &Palette, (spoken, port): (&str, &str), width: f32) {
    let (place, label) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, spoken));
    clip_node(ui, &label);
    let at = place.min + vec2(2.0, 0.0);
    written(
        ui,
        port,
        strong(TEXT),
        palette.ink,
        at,
        place.size() - vec2(1.0, 0.0),
    );
    label.on_hover_text(spoken);
}

fn button<'a>(spoken: &'a str, port: &'a str) -> Button<'a> {
    Button::text(spoken, Look::Framed)
        .shows(port)
        .strong()
        .opens_list()
        .tip(spoken)
}

/// Un câble, son bout sur l'équipement `left` d'abord : deux câbles d'un faisceau peuvent aller en sens contraire.
fn row<'a>(document: &Document, link: &'a Link, left: &ObjectId) -> Row<'a> {
    let sides = if link.a.device == *left {
        [(Side::Source, &link.a), (Side::Destination, &link.b)]
    } else {
        [(Side::Destination, &link.b), (Side::Source, &link.a)]
    };
    Row {
        link: &link.id,
        ends: sides.map(|(side, end)| {
            let (device, port) = super::end_names(document, end);
            (
                side,
                texts::port_of(device, port),
                texts::port_name(port).to_owned(),
            )
        }),
    }
}

/// La place de la liste : sous la barre, sinon dessus, d'un bord ou de l'autre. La première qui est entière et ne cache rien de
/// `hidden`, sinon celle qui en cache le moins.
fn spot(size: egui::Vec2, bar: Rect, free: Rect, hidden: &[Rect]) -> Pos2 {
    let tops = [bar.bottom() + AWAY, bar.top() - AWAY - size.y];
    let lefts = [bar.left(), bar.right() - size.x];
    let inside = |value: f32, low: f32, high: f32| value.min(high).max(low);
    let spots = tops.into_iter().flat_map(|top| {
        lefts.map(|left| {
            let left = inside(left, free.left(), free.right() - size.x);
            Rect::from_min_size(pos2(left, top), size)
        })
    });
    let cost = |place: &Rect| {
        let shared = |other: &Rect| {
            let common = place.intersect(*other);
            common.width().max(0.0) * common.height().max(0.0)
        };
        let out = (free.top() - place.top()).max(0.0) + (place.bottom() - free.bottom()).max(0.0);
        // Un pixel de trop vient d'un arrondi.
        let out = if out < 1.0 { 0.0 } else { 1_000.0 * out };
        out + hidden.iter().map(shared).sum::<f32>()
    };
    let best = spots.reduce(|best, one| if cost(&one) < cost(&best) { one } else { best });
    best.map_or(free.min, |place| place.min)
}
