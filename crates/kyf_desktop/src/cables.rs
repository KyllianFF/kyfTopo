//! Le menu des câbles, chacun avec son trait, et la barre d'un câble choisi (planche 2B).

mod bundle;
mod read;

use crate::bar::{FOOTER, drop_down};
use crate::theme::{self, Palette, TEXT, regular, shadow, strong};
use crate::widgets::{
    Button, GAP, Glyph, HEIGHT, ISLAND_PAD, Line, Look, RULE, bound, menu_title, panel_frame, rule, strip,
    strip_width, written,
};
use bundle::{LIST, List};
use eframe::egui::{
    self, Color32, Event, EventFilter, FocusDirection, Id, Key, Painter, PointerButton, Popup, Pos2, Rect,
    Response, ScrollArea, Sense, Shape, Stroke, Ui, accesskit::Role, pos2, vec2,
};
use kyf_app::model::{CableShape, Document, Link, Medium, ObjectId};
use kyf_app::session::{Beside, Session};
use kyf_app::texts::{self, AUTOMATIC, MEDIA};
use kyf_app::{LinkSetting, Side, medium_stroke};

/// Largeur du menu des câbles, et de la liste des types.
const MENU: f32 = 280.0;
/// Ce qu'un trait prend avant le nom, et sa longueur.
pub(crate) const SAMPLE: (f32, f32) = (52.0, 40.0);
/// Ce que le menu laisse de la fenêtre, au moins : la barre des outils et les marges.
const LEFT: f32 = 96.0;
/// Le titre du menu de « Connecter », son cadre, et ce qui reste libre autour de lui.
const AROUND: f32 = 24.0 + 10.0 + 8.0;
/// Le titre du menu.
const TITLE: &str = "Tirer un câble";
const KIND: &str = "Type de câble";
/// Dans la barre d'un câble : la largeur d'un nom d'équipement, au moins et au plus, puis ce qui l'entoure.
const NAME: (f32, f32) = (24.0, 150.0);
const NAME_PAD: (f32, f32) = (7.0, 6.0);
/// La largeur d'un nom, au moins, quand la barre se fait étroite pour moins cacher : « SW-C… » se reconnaît encore.
const SHORT: f32 = 45.0;
/// La largeur d'un nom de port, au plus : sur deux rangées, puis sur une.
const PORT: (f32, f32) = (90.0, 130.0);
/// Entre les deux bouts.
const ARROW: f32 = 20.0;
/// Entre deux rangées.
const ROWS: f32 = 9.0;

/// Ce que demande la barre d'un câble.
#[derive(Clone, Debug)]
pub enum Change {
    /// Montrer les ports de ce bout, ou les cacher.
    Port(ObjectId, Side),
    /// Cacher les ports : une autre liste s'ouvre.
    Leave,
    Set(LinkSetting),
    Remove,
}

/// Le menu de « Connecter ». Rend le support choisi : `Some(None)` pour « Automatique ».
pub fn menu(button: &Response, palette: &Palette) -> Option<Option<Medium>> {
    let mut picked = None;
    drop_down(button, palette, TITLE, |ui| {
        menu_title(ui, palette, TITLE, MENU);
        // Entre l'en-tête et le pied.
        let most = ui.ctx().content_rect().height() - crate::strip::HEIGHT - FOOTER - AROUND;
        scrolled(ui, (MEDIA.len() + 1, most), |ui| {
            let automatic = [(None, AUTOMATIC)].into_iter();
            for (medium, name) in automatic.chain(MEDIA.map(|(medium, name)| (Some(medium), name))) {
                if line(ui, palette, (medium, name), None).clicked() {
                    picked = Some(medium);
                }
            }
        });
    });
    picked
}

/// La liste des supports sous ce bouton. `medium` : celui qui est retenu. Rend celui que l'on choisit.
pub(crate) fn media(
    button: &Response,
    palette: &Palette,
    title: &str,
    medium: Option<Medium>,
) -> Option<Medium> {
    let mut picked = None;
    drop_down(button, palette, title, |ui| {
        menu_title(ui, palette, title, MENU);
        let most = ui.ctx().content_rect().height() - LEFT - 24.0;
        scrolled(ui, (MEDIA.len(), most), |ui| {
            for (own, name) in MEDIA {
                let on = Some(medium == Some(own));
                if line(ui, palette, (Some(own), name), on).clicked() {
                    picked = Some(own);
                }
            }
        });
    });
    picked
}

/// Les lignes d'un menu plus haut que `most` défilent, et celle du clavier se voit toujours.
fn scrolled(ui: &mut Ui, (lines, most): (usize, f32), content: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical()
        .max_height(most)
        .min_scrolled_height(most.min(lines as f32 * 30.0))
        .show(ui, content);
}

/// Une ligne : le trait, puis le nom. `on` : retenue ou non, dans une liste où l'on choisit.
fn line(
    ui: &mut Ui,
    palette: &Palette,
    (medium, name): (Option<Medium>, &str),
    on: Option<bool>,
) -> Response {
    let role = on.map_or(Role::MenuItem, |_| Role::MenuItemRadio);
    let line = Line::new(role, name, MENU).indent(SAMPLE.0).on(on == Some(true));
    let response = line.show(ui, palette);
    let from = pos2(response.rect.left() + 10.0, response.rect.center().y);
    let is_lit = response.hovered() || response.has_focus() || on == Some(true);
    sample(ui.painter(), palette, medium, from, is_lit);
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Le trait d'un support, à 100 %.
pub(crate) fn sample(painter: &Painter, palette: &Palette, medium: Option<Medium>, from: Pos2, is_lit: bool) {
    sample_of(painter, palette, medium, (from, SAMPLE.1), is_lit);
}

/// Le même, de cette longueur.
pub(crate) fn sample_of(
    painter: &Painter,
    palette: &Palette,
    medium: Option<Medium>,
    (from, length): (Pos2, f32),
    is_lit: bool,
) {
    let stroke = medium_stroke(medium);
    let color = match medium {
        // En contraste élevé, le fond du survol est blanc : les couleurs des câbles n'y tranchent plus.
        _ if is_lit && palette.scene == kyf_scene::theme::Theme::Contrast => palette.on_active,
        Some(_) => theme::color(palette.scene, stroke.token),
        None => palette.second,
    };
    let line = Stroke::new(stroke.width as f32, color);
    let ends = [from, from + vec2(length, 0.0)];
    dashed(painter, &ends, line, &dashes(&stroke));
}

/// Les tirets d'un trait en pixels, plein et vide tour à tour. Rien : un trait plein.
pub fn dashes(stroke: &kyf_scene::Stroke) -> Vec<f32> {
    // Un bout rond allonge le plein et raccourcit le vide.
    let round = if stroke.flat_dashes() { 0.0 } else { stroke.width };
    let steps = stroke.dash.into_iter().flatten();
    let more = [round, -round].into_iter().cycle();
    steps.zip(more).map(|(step, more)| (step + more) as f32).collect()
}

/// Un trait droit, avec ses tirets.
pub fn dashed(painter: &Painter, ends: &[Pos2; 2], line: Stroke, dashes: &[f32]) {
    let shapes = match dashes {
        [] => vec![Shape::line(ends.to_vec(), line)],
        _ => {
            let every = |first: usize| dashes.iter().copied().skip(first).step_by(2).collect::<Vec<_>>();
            Shape::dashed_line_with_offset(ends, line, &every(0), &every(1), 0.0)
        }
    };
    painter.extend(shapes);
}

/// La barre d'un câble choisi. Un câble seul y montre le port de ses deux bouts, un faisceau ouvre leur liste (planche 2F).
#[derive(Default)]
pub struct CableBar {
    near: Beside,
    /// Sa place, qu'elle se voie ou que le menu des ports la cache.
    place: Option<Rect>,
    /// Les boutons des deux ports ; pour un faisceau, celui de leur liste. Aucun si la barre ne s'est pas montrée.
    ports: Vec<Id>,
    /// Les ports d'un faisceau.
    list: List,
    /// Le dernier bouton de port a été appuyé au clavier.
    by_key: bool,
    /// Le clavier y revient d'un menu où son cadre ne se voyait pas : il attend une flèche ou Tab.
    is_quiet: bool,
}

/// Un bout du câble, dans la barre.
struct End<'a> {
    device: &'a str,
    port: &'a str,
    /// Ce qui s'en écrit.
    shown: String,
    /// Ce que dit le lecteur d'écran, et la bulle.
    spoken: String,
}

/// Le nom de l'équipement de ce bout, et celui de son port s'il en a un.
fn end_names<'a>(document: &'a Document, end: &kyf_app::model::End) -> (&'a str, Option<&'a str>) {
    let device = document.device(&end.device);
    let mut ports = device.into_iter().flat_map(|device| &device.interfaces);
    let port = ports.find(|port| Some(&port.id) == end.interface.as_ref());
    (
        device.map_or("", |device| &*device.name),
        port.map(|port| &*port.name),
    )
}

/// Ce texte, s'il a sa place. Trop long, il perd son début : le numéro d'un port est à la fin.
fn tail(text: &str, fits: impl Fn(&str) -> bool) -> String {
    let (mut shown, mut left) = (text.to_owned(), text.chars());
    while !fits(&shown) && left.next().is_some() {
        shown = format!("…{}", left.as_str());
    }
    shown
}

impl<'a> End<'a> {
    fn new(document: &'a Document, end: &kyf_app::model::End) -> Self {
        let (device, port) = end_names(document, end);
        Self {
            device: texts::named(device),
            port: texts::port_name(port),
            shown: String::new(),
            spoken: texts::port_of(device, port),
        }
    }
}

/// Les deux bouts d'un câble, et la place de leurs noms.
struct Ends<'a> {
    ends: [End<'a>; 2],
    names: [f32; 2],
    /// Les ports sur une rangée, le reste sur une autre.
    is_double: bool,
}

impl<'a> Ends<'a> {
    /// `free` : la largeur que la barre peut prendre ; `least` : celle d'un nom, au moins.
    fn new(ui: &Ui, session: &'a Session, link: &Link, is_double: bool, (free, least): (f32, f32)) -> Self {
        let ends = [&link.a, &link.b].map(|end| End::new(session.document(), end));
        let wide = |name: &str| {
            let name = ui
                .painter()
                .layout_no_wrap(name.to_owned(), regular(TEXT), Color32::PLACEHOLDER);
            name.size().x.ceil()
        };
        let names = [wide(ends[0].device), wide(ends[1].device)];
        let mut own = Self {
            ends,
            names: names.map(|name| name.min(NAME.1)),
            is_double,
        };
        own.shorten(ui, if is_double { PORT.0 } else { PORT.1 });
        if is_double {
            own.names = [0.0; 2];
            // Un nom court laisse sa place à l'autre.
            let room = free - own.width(ui);
            let first = names[0].min((room / 2.0).max(room - names[1]).floor());
            let second = names[1].min((room - first).floor());
            own.names = [(first, names[0]), (second, names[1])]
                .map(|(name, whole)| name.clamp(least.min(whole).max(NAME.0), NAME.1));
        }
        own
    }

    /// Écrit les ports dans cette largeur.
    fn shorten(&mut self, ui: &Ui, most: f32) {
        let fits = |text: &str| {
            let text = ui
                .painter()
                .layout_no_wrap(text.to_owned(), strong(TEXT), Color32::PLACEHOLDER);
            text.size().x <= most
        };
        for end in &mut self.ends {
            end.shown = tail(end.port, fits);
        }
    }

    fn button(&self, rank: usize) -> Button<'_> {
        let end = &self.ends[rank];
        Button::text(&end.spoken, Look::Framed)
            .shows(&end.shown)
            .strong()
            .tight(self.is_double)
            .tip(&end.spoken)
            .opens_list()
    }

    /// La largeur de cette rangée, marges de la barre comprises.
    fn width(&self, ui: &Ui) -> f32 {
        let buttons = [self.button(0), self.button(1)];
        let names = self.names.iter().map(|name| name + NAME_PAD.0 + NAME_PAD.1 + GAP);
        strip_width(ui, buttons.iter().map(Some)) + names.sum::<f32>() + ARROW + GAP
    }

    /// Pose les deux bouts. Rend leurs boutons.
    fn show(&self, ui: &mut Ui, palette: &Palette, open: Option<Side>, rings: bool) -> [Response; 2] {
        [(0, Side::Source), (1, Side::Destination)].map(|(rank, side)| {
            if rank == 1 {
                let (place, _) = ui.allocate_exact_size(vec2(ARROW, HEIGHT), Sense::hover());
                Glyph::Both.paint_in(ui.painter(), place.center(), 14.0, palette.second);
            }
            // Le bouton dit déjà l'équipement au lecteur d'écran.
            let (before, after) = NAME_PAD;
            let room = vec2(self.names[rank], HEIGHT);
            let (place, _) = ui.allocate_exact_size(room + vec2(before + after, 0.0), Sense::hover());
            let at = place.min + vec2(before, 0.0);
            // L'arrondi ne coupe pas un nom qui a sa place.
            let room = room + vec2(1.0, 0.0);
            written(
                ui,
                self.ends[rank].device,
                regular(TEXT),
                palette.second,
                at,
                room,
            );
            let is_open = open == Some(side);
            let button = self.button(rank).open(is_open).expands(is_open).rings(rings);
            button.show(ui, palette)
        })
    }
}

/// Ce que la barre montre des ports : les deux d'un câble, ou combien de câbles a le faisceau.
enum Plugs<'a> {
    Ends(Ends<'a>),
    Bundle { name: String, is_double: bool },
}

impl Plugs<'_> {
    fn is_double(&self) -> bool {
        match self {
            Self::Ends(ends) => ends.is_double,
            Self::Bundle { is_double, .. } => *is_double,
        }
    }

    fn width(&self, ui: &Ui) -> f32 {
        match self {
            Self::Ends(ends) => ends.width(ui),
            Self::Bundle { name, .. } => strip_width(ui, [Some(&list_button(name))].into_iter()),
        }
    }
}

/// « 2 câbles ».
fn list_button(name: &str) -> Button<'_> {
    Button::text(name, Look::Framed).strong().opens_list().tip(LIST)
}

impl CableBar {
    /// La pose près du milieu du câble, ou de ce qui s'en voit, sans cacher ses bouts. `free` : ce que les barres laissent du plan.
    /// `open` : le bout dont les ports se montrent, et vrai si leur menu couperait la barre en deux : elle attend alors qu'il se ferme. La
    /// liste d'un faisceau l'attend toujours.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (corner, free): (Pos2, Rect),
        open: Option<(Side, bool)>,
    ) -> Option<Change> {
        self.place = None;
        let links = session.chosen_cables().unwrap_or_default();
        self.list.keep_for(session.selection());
        let first = *links.first()?;
        let inside = free.translate(-corner.to_vec2());
        let point = |pos: Pos2| kyf_scene::Point::new(f64::from(pos.x), f64::from(pos.y));
        let inside = kyf_scene::Rect::from_points(point(inside.min), point(inside.max));
        let medium = links
            .iter()
            .all(|link| link.medium == first.medium)
            .then_some(first.medium);
        let shown = medium.map_or("Types différents", texts::medium_name);
        if !session.changes() {
            self.read(ui, palette, session, (&links, shown), (corner, free, inside));
            return None;
        }
        let name = format!("{KIND} : {shown}");
        let all_angled = links.iter().all(|link| {
            let shape = link.shape.unwrap_or(session.document().cabling().shape);
            shape == CableShape::Angled
        });
        let kind = Button::text(&name, Look::Bare)
            .shows(shown)
            .opens_list()
            .tip(KIND);
        let angle = Button::glyph("Câble coudé à angle droit", Glyph::Angle).held(all_angled);
        let remove = Button::glyph("Retirer le câble", Glyph::Trash).tip("Retirer le câble (Suppr)");
        let all = [Some(&kind), Some(&angle), Some(&remove)];
        let size = vec2(strip_width(ui, all.into_iter()), HEIGHT + 2.0 * ISLAND_PAD);
        // Une rangée ; si elle ne tient pas ou cache quelque chose, deux ; puis deux plus étroites, les noms coupés.
        let usual = (free.width(), NAME.0);
        let mut ways: Vec<_> = [(false, usual), (true, usual), (true, (size.x, SHORT))]
            .into_iter()
            .map(|(is_double, room)| {
                let plugs = if links.len() == 1 {
                    Plugs::Ends(Ends::new(ui, session, first, is_double, room))
                } else {
                    let name = texts::cables(links.len());
                    Plugs::Bundle { name, is_double }
                };
                let width = plugs.width(ui);
                let size = if is_double {
                    vec2(width.max(size.x), size.y + ROWS + HEIGHT)
                } else {
                    // Le filet prend la place des marges de l'une des deux rangées.
                    vec2(width + size.x - 2.0 * ISLAND_PAD + RULE + 2.0 * GAP, size.y)
                };
                (plugs, size)
            })
            .collect();
        let ids: Vec<_> = links.iter().map(|link| &link.id).collect();
        let sizes: Vec<_> = ways.iter().map(|(_, size)| point(size.to_pos2())).collect();
        let (at, rank) = self.near.find(session, &ids, &sizes, &inside)?;
        let (shown, size) = ways.swap_remove(rank);
        let at = corner + vec2(at.x as f32, at.y as f32);
        let place = Rect::from_min_size(at, size);
        self.place = Some(place);
        if open.is_some_and(|(_, is_cut)| is_cut) {
            return None;
        }
        let open = open.map(|(side, _)| side);
        self.is_quiet &= !ui.input(|input| input.events.iter().any(moves_keyboard));
        let (mut change, mut takes_over) = (None, false);
        egui::Area::new(Id::unique("Câble choisi"))
            .accessible_name("Câble choisi")
            .role(Role::Group)
            .fixed_pos(at)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let mut stops = Vec::new();
                let list = &mut self.list;
                let mut plugs = |ui: &mut Ui, change: &mut Option<Change>| match &shown {
                    Plugs::Ends(ends) => {
                        let buttons = ends.show(ui, palette, open, !self.is_quiet);
                        for (button, side) in buttons.iter().zip([Side::Source, Side::Destination]) {
                            if button.clicked() {
                                self.by_key = !button.clicked_by(PointerButton::Primary);
                                *change = Some(Change::Port(first.id.clone(), side));
                            }
                        }
                        self.ports = buttons.iter().map(|button| button.id).collect();
                        buttons.to_vec()
                    }
                    Plugs::Bundle { name, .. } => {
                        // Le menu des ports prend la place de la liste.
                        let is_open = list.is_open() && open.is_none();
                        let button = list_button(name).open(is_open).expands(is_open);
                        let button = button.rings(!self.is_quiet).show(ui, palette);
                        if button.clicked() && open.is_some() {
                            *change = Some(Change::Leave);
                        } else if button.clicked() {
                            list.toggle(&links, !button.clicked_by(PointerButton::Primary));
                        }
                        self.ports = vec![button.id];
                        vec![button]
                    }
                };
                let takes_over = &mut takes_over;
                let others = |ui: &mut Ui, change: &mut Option<Change>| {
                    let kind = kind.show(ui, palette);
                    *takes_over |= kind.clicked();
                    let list = Popup::default_response_id(&kind);
                    if kind.clicked() && open.is_some() {
                        *change = Some(Change::Leave);
                    }
                    if let Some(own) = media(&kind, palette, KIND, medium) {
                        *change = Some(Change::Set(LinkSetting::Medium(own)));
                    }
                    let is_open = Popup::is_id_open(ui.ctx(), list);
                    ui.ctx()
                        .accesskit_node_builder(kind.id, |node| node.set_expanded(is_open));
                    let angle = angle.show(ui, palette);
                    if angle.clicked() {
                        let shape = if all_angled {
                            CableShape::Straight
                        } else {
                            CableShape::Angled
                        };
                        *change = Some(Change::Set(LinkSetting::Shape(shape)));
                    }
                    let remove = remove.show(ui, palette);
                    if remove.clicked() {
                        *change = Some(Change::Remove);
                    }
                    [kind, angle, remove]
                };
                panel_frame(palette).shadow(shadow(palette)).show(ui, |ui| {
                    if shown.is_double() {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.vertical(|ui| {
                            stops.extend(strip(ui, |ui| plugs(ui, &mut change)));
                            let line = vec2(size.x - 2.0 * ISLAND_PAD, ROWS);
                            let (line, _) = ui.allocate_exact_size(line, Sense::hover());
                            let line = Rect::from_center_size(line.center(), vec2(line.width(), 1.0));
                            ui.painter().rect_filled(line, 0, palette.rule);
                            stops.extend(strip(ui, |ui| others(ui, &mut change)));
                        });
                    } else {
                        strip(ui, |ui| {
                            stops.extend(plugs(ui, &mut change));
                            rule(ui, palette);
                            stops.extend(others(ui, &mut change));
                        });
                    }
                });
                bound(ui);
                walk(ui, &stops, 1);
            });
        if takes_over {
            self.list.close();
        }
        if self.list.is_open() && open.is_none() {
            let places = (corner, free, place);
            let asked = self
                .list
                .show(ui, palette, (session, &links), places, !self.is_quiet);
            if let Some((asked, by_key)) = asked {
                self.by_key = by_key;
                change = Some(asked);
            }
        }
        change
    }

    /// Où elle est, même si le menu des ports la cache.
    pub fn place(&self) -> Option<Rect> {
        self.place
    }

    /// Ferme la liste des ports d'un faisceau. `keyboard` : ce qui avait le clavier ; si c'était elle, il revient au bouton qui l'ouvre.
    /// Faux si elle était fermée.
    pub fn close_list(&mut self, ctx: &egui::Context, keyboard: Option<Id>) -> bool {
        let was_open = self.list.is_open();
        let had_keyboard = keyboard.is_some_and(|id| self.list.holds(id) || self.ports.contains(&id));
        self.list.close();
        if let Some(button) = self.ports.first().filter(|_| was_open && had_keyboard) {
            ctx.memory_mut(|memory| memory.request_focus(*button));
        }
        if was_open {
            ctx.request_repaint();
        }
        was_open
    }

    /// Rend le clavier au bouton de ce bout, une fois ses ports cachés. `rings` : le cadre du clavier se voyait dans leur menu. Faux si la
    /// barre ne se voit pas.
    pub fn take_keyboard(&mut self, ui: &Ui, (link, side): (&ObjectId, Side), rings: bool) -> bool {
        // La liste revient avec sa barre, une fois le tracé refait.
        if !self.list.take_keyboard(link, side) {
            if self.place.is_none() {
                return false;
            }
            let Some(button) = self
                .ports
                .get(usize::from(side == Side::Destination))
                .or(self.ports.first())
            else {
                return false;
            };
            ui.memory_mut(|memory| memory.request_focus(*button));
        }
        self.is_quiet = !rings && !self.by_key;
        ui.ctx().request_repaint();
        true
    }
}

/// Le sens d'une flèche parmi des boutons rangés sur tant de colonnes : plus loin, ou en arrière.
fn way(event: &Event, columns: isize) -> isize {
    match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if modifiers.is_none() => match key {
            Key::ArrowRight => 1,
            Key::ArrowLeft => -1,
            Key::ArrowDown => columns,
            Key::ArrowUp => -columns,
            _ => 0,
        },
        _ => 0,
    }
}

/// Vrai si cette touche mène le clavier ailleurs.
fn moves_keyboard(event: &Event) -> bool {
    let is_tab = matches!(
        event,
        Event::Key {
            key: Key::Tab,
            pressed: true,
            ..
        }
    );
    is_tab || way(event, 1) != 0
}

/// Les flèches vont d'un bouton à l'autre, sans sortir du groupe. Rend celui où va le clavier.
pub(crate) fn walk<'a>(ui: &Ui, stops: &'a [Response], columns: isize) -> Option<&'a Response> {
    let own = stops.iter().position(Response::has_focus)?;
    let by: isize = ui.input(|input| input.events.iter().map(|event| way(event, columns)).sum());
    let next = own.checked_add_signed(by).filter(|next| *next < stops.len());
    let next = next.unwrap_or(own);
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(stops[own].id, filter);
        if by != 0 {
            // egui irait aussi au voisin.
            memory.move_focus(FocusDirection::None);
            memory.request_focus(stops[next].id);
        }
    });
    (by != 0).then(|| &stops[next])
}
