//! Le clavier sur le plan : d'un objet à l'autre, dans l'ordre où l'on lit.
//!
//! Tab ne connaît jamais plus de trois objets : celui qui a le clavier, le précédent et le suivant. Après le dernier, il n'y a plus
//! de suivant : Tab sort du plan. Un lecteur d'écran, lui, trouve tous les équipements à l'écran : voir [`Session::in_sight`].

use super::{Insets, MIN_TARGET, Session};
use crate::area_texts;
use crate::focus::Target;

use crate::texts;
use kyf_model::{Device, ObjectId};
use kyf_scene::{Item, MIN_ZOOM, Point, Rect, Shape, View};
use std::collections::HashMap;

/// Un objet que le clavier atteint.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// L'objet. Pour un agrégat, son premier câble.
    pub id: ObjectId,
    /// Ce que dit le lecteur d'écran : « SW-Core, Switch de cœur (core), 10.0.99.1, choisi ».
    pub name: String,
    /// Vrai s'il est choisi.
    pub chosen: bool,
    /// Sa place, en pixels d'écran. Elle peut être hors de l'écran.
    pub place: Rect,
}

/// Les zones à déclarer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spots {
    /// Où mène Maj+Tab.
    pub previous: Option<Spot>,
    /// L'objet qui a le clavier. Tant que le plan ne l'a pas, celui par où l'on y entre, et il est alors le seul.
    pub current: Option<Spot>,
    /// Où mène Tab.
    pub next: Option<Spot>,
}

impl Session {
    /// L'objet qui a le clavier.
    pub fn current(&self) -> Option<&ObjectId> {
        self.current.as_ref()
    }

    /// L'objet courant et ses deux voisins. On entre dans le plan par ce qui est choisi, sinon par la première zone ou le premier
    /// équipement à l'écran, dans l'ordre où l'on lit, sinon par le tout premier objet.
    pub fn spots(&self) -> Spots {
        self.stops(false)
    }

    /// La même chose, sans s'arrêter sur les câbles si `devices` est vrai : celui que l'on tient va d'un équipement à l'autre.
    pub fn stops(&self, devices: bool) -> Spots {
        let order = &self.plan.order;
        let stops = |target: &&Target| match target {
            Target::Device(_) => true,
            Target::Relation(rank) => !devices && self.reaches(*rank),
            Target::Cable(_) | Target::Cables(_) | Target::Exit(_) | Target::Area(_) | Target::Note(_) => {
                !devices
            }
        };
        let current = self.current.as_ref();
        let Some(place) = current.and_then(|id| self.place_in_order(id)) else {
            // Arrivé depuis peu : le plan ne le connaît pas, et ses voisins non plus.
            if let Some(spot) = current.and_then(|id| self.late_spot(id)) {
                return Spots {
                    current: Some(spot),
                    ..Spots::default()
                };
            }
            let screen = Rect::from_points(Point::default(), self.size);
            let entry = self.selection.first().and_then(|id| self.place_in_order(id));
            let entry = entry.or_else(|| {
                order.iter().position(|target| match target {
                    Target::Device(_) | Target::Area(_) if stops(&target) => self
                        .place_of(*target)
                        .is_some_and(|place| screen.intersects(&place)),
                    Target::Device(_)
                    | Target::Area(_)
                    | Target::Note(_)
                    | Target::Cable(_)
                    | Target::Cables(_)
                    | Target::Exit(_)
                    | Target::Relation(_) => false,
                })
            });
            let first = order[entry.unwrap_or(0).min(order.len())..].iter();
            return Spots {
                current: first.filter(stops).filter_map(|target| self.spot(*target)).next(),
                ..Spots::default()
            };
        };
        Spots {
            previous: order[..place]
                .iter()
                .rev()
                .filter(stops)
                .find_map(|target| self.spot(*target)),
            current: self.spot(order[place]),
            next: order[place + 1..]
                .iter()
                .filter(stops)
                .find_map(|target| self.spot(*target)),
        }
    }

    /// Tout ce qu'un lecteur d'écran trouve sur le plan, dans l'ordre où l'on lit : les arrêts de Tab, que désigne `true`, et toutes
    /// les autres zones et tous les autres équipements à l'écran.
    pub fn in_sight(&self, stops: Spots) -> Vec<(Spot, bool)> {
        let screen = Rect::from_points(Point::default(), self.size);
        let mut stops: Vec<Spot> = [stops.previous, stops.current, stops.next]
            .into_iter()
            .flatten()
            .collect();
        let mut all = Vec::new();
        // Comptés une fois pour toutes les zones.
        let areas = self.sheet.areas().iter().map(|area| &area.id);
        let held: HashMap<&ObjectId, usize> = areas.zip(kyf_edit::held(&self.sheet)).collect();
        for target in &self.plan.order {
            let shown = self.plan.document();
            let id = match target {
                Target::Device(rank) => shown.devices().get(*rank).map(|device| &device.id),
                Target::Cable(rank) => shown.links().get(*rank).map(|link| &link.id),
                Target::Exit(rank) => self.plan.leaving(*rank).next(),
                Target::Relation(rank) => shown.relations().get(*rank).map(|own| &own.id),
                Target::Area(rank) => shown.areas().get(*rank).map(|area| &area.id),
                Target::Note(rank) => shown.notes().get(*rank).map(|note| &note.id),
                Target::Cables(_) => None,
            };
            if let Some(rank) = stops.iter().position(|stop| Some(&stop.id) == id) {
                all.push((stops.remove(rank), true));
            } else if matches!(target, Target::Device(_) | Target::Area(_) | Target::Note(_))
                && self
                    .place_of(*target)
                    .is_some_and(|place| screen.intersects(&place))
            {
                all.extend(self.spot_among(*target, &held).map(|spot| (spot, false)));
            }
        }
        // Le plan ne montre pas encore celui qui vient d'arriver.
        all.extend(stops.into_iter().map(|stop| (stop, true)));
        all
    }

    /// Donne le clavier à un objet, ou à aucun. La vue glisse juste assez pour le montrer entre les barres.
    pub fn go_to(&mut self, id: Option<&ObjectId>, insets: Insets) {
        self.current = id.cloned();
        if let Some(id) = id {
            self.show(id, insets);
        }
    }

    /// Donne le clavier à un objet, sans bouger la vue.
    pub fn hold(&mut self, id: &ObjectId) {
        self.current = Some(id.clone());
    }

    /// Vrai si cet objet se voit en entier entre les barres.
    pub fn sees(&self, id: &ObjectId, insets: Insets) -> bool {
        self.place(id).is_some_and(|place| {
            let across = place.min.x >= insets.left && place.max.x <= self.size.x - insets.right;
            across && place.min.y >= insets.top && place.max.y <= self.size.y - insets.bottom
        })
    }

    /// Fait glisser la vue juste assez pour montrer un objet.
    pub(crate) fn show(&mut self, id: &ObjectId, insets: Insets) {
        let Some(place) = self.place(id) else { return };
        let area = Rect {
            min: Point::new(insets.left, insets.top),
            max: Point::new(self.size.x - insets.right, self.size.y - insets.bottom),
        };
        let fits = place.width() <= area.width() && place.height() <= area.height();
        let is_drawn = || self.area(id).is_some() || self.note(id).is_some();
        if self.sheet.rank(id).is_some() || fits && is_drawn() {
            self.slide_to(&place, insets);
        } else if !area.intersects(&place) {
            // Un câble peut être plus long que l'écran : en voir une partie suffit.
            let (from, to) = (place.center(), area.center());
            self.pan_by(to.x - from.x, to.y - from.y);
        }
    }

    /// La vue qui montre tous ces objets entre les barres, avec ce qui s'écrit à côté : celle de maintenant s'ils s'y voient déjà, glissée
    /// juste assez s'ils y tiennent, reculée sinon. Elle est seulement rendue : rien ne bouge.
    pub fn view_of(&mut self, ids: &[ObjectId], insets: Insets) -> View {
        /// Les textes ne rétrécissent pas autant que le plan : on recule en plusieurs fois.
        const STEPS: usize = 12;
        let before = self.view;
        let width = (self.size.x - insets.left - insets.right).max(1.0);
        let height = (self.size.y - insets.top - insets.bottom).max(1.0);
        for _ in 0..STEPS {
            let places = ids.iter().filter_map(|id| self.surrounds(id));
            let Some(place) = places.reduce(|all, one| all.union(&one)) else {
                break;
            };
            let share = (width / place.width()).min(height / place.height());
            if share >= 1.0 || self.view.zoom <= MIN_ZOOM {
                self.slide_to(&place, insets);
                break;
            }
            let center = Point::new(insets.left + width / 2.0, insets.top + height / 2.0);
            let middle = self.view.to_plan(place.center());
            self.change_zoom(self.view.zoom * share.min(0.98));
            self.look_at(middle, center);
        }
        let found = self.view;
        self.set_view(before);
        // L'arrondi d'un calcul n'est pas un mouvement.
        let moves = (found.origin.x - before.origin.x).hypot(found.origin.y - before.origin.y) * before.zoom;
        if found.zoom == before.zoom && moves < 0.01 {
            before
        } else {
            found
        }
    }

    /// La vue qui met cet équipement, avec ce qui s'écrit à côté, au milieu de ce que laissent les barres. Le zoom reste. Elle est
    /// seulement rendue : rien ne bouge. `None` s'il n'est pas sur la page.
    pub fn view_around(&self, id: &ObjectId, insets: Insets) -> Option<View> {
        let place = self.surrounds(id)?.center();
        let x = (insets.left + self.size.x - insets.right) / 2.0;
        let y = (insets.top + self.size.y - insets.bottom) / 2.0;
        let mut view = self.view;
        view.origin.x += (place.x - x) / view.zoom;
        view.origin.y += (place.y - y) / view.zoom;
        Some(view)
    }

    /// Fait glisser la vue juste assez pour montrer les équipements, les zones et les notes choisis entre les barres.
    pub(crate) fn show_selection(&mut self) {
        let chosen = self.selection().iter().filter_map(|id| self.sheet.device(id));
        let places = chosen.map(|device| self.place_of_device(device));
        let areas = self.selected_areas().into_iter();
        let places = places.chain(areas.map(|area| self.place_of_area(area)));
        let notes = self.selected_notes().into_iter();
        let places = places.chain(notes.filter_map(|note| self.place_of_note(note)));
        if let Some(place) = places.reduce(|all, one| all.union(&one)) {
            self.slide_to(&place, self.room);
        }
    }

    /// Fait glisser la vue juste assez pour montrer cette place de l'écran.
    fn slide_to(&mut self, place: &Rect, insets: Insets) {
        let x = slide(
            (place.min.x, place.max.x),
            (insets.left, self.size.x - insets.right),
        );
        let y = slide(
            (place.min.y, place.max.y),
            (insets.top, self.size.y - insets.bottom),
        );
        self.pan_by(x, y);
    }

    /// Le pointeur vient de choisir un objet : si le plan a le clavier, Tab repart de là.
    pub(crate) fn move_keyboard(&mut self, id: &ObjectId) {
        if self.current.is_some() {
            self.current = Some(id.clone());
        }
    }

    /// Choisit un objet seul : un câble d'un agrégat vient avec les autres.
    pub(crate) fn choose(&mut self, id: &ObjectId) {
        if let Some(target) = self.target_of(id) {
            self.select_only(self.objects(target));
        }
    }

    /// La place d'un objet, en pixels d'écran, là où il se voit : un déplacement en cours compte. `None` pour un câble que le plan ne
    /// montre pas encore.
    pub fn place(&self, id: &ObjectId) -> Option<Rect> {
        match self.sheet.device(id) {
            Some(device) => Some(self.place_of_device(device)),
            None => match (self.area(id), self.note(id)) {
                (Some(area), _) => Some(self.place_of_area(area)),
                (None, Some(note)) => self.place_of_note(note),
                (None, None) => match self.target_of(id) {
                    Some(target) => self.place_of(target),
                    None => self.place_of_lead(id),
                },
            },
        }
    }

    /// Ce qu'entoure le cadre du clavier : l'objet et, pour un équipement, ce qui s'écrit à côté de lui. Le cadre ne barre ainsi jamais
    /// son nom.
    pub fn surrounds(&self, id: &ObjectId) -> Option<Rect> {
        let place = self.place(id)?;
        Some(self.text_place(id).map_or(place, |text| place.union(&text)))
    }

    /// La place à l'écran de ce qui s'écrit à côté d'un équipement : son nom et son adresse. `None` si rien ne s'y écrit à ce zoom.
    pub fn text_place(&self, id: &ObjectId) -> Option<Rect> {
        let place = self.place(id)?;
        let shown = self.plan.document();
        let rank = shown.rank(id)?;
        let from = shown.devices().get(rank)?;
        let own = Target::Device(rank);
        let written = self.plan.ties.written(rank).iter();
        let written = written.filter_map(|item| self.scene().items.get(*item));
        let revealed = self.revealed().filter(|(_, target)| *target == own);
        // Un équipement déplacé emporte ses textes, que le plan montre encore à l'ancienne place.
        let old = self.view.to_screen(Point::new(from.position.x, from.position.y));
        let (x, y) = (place.center().x - old.x, place.center().y - old.y);
        let texts = written.chain(revealed.map(|(item, _)| item)).filter_map(|item| {
            let text = item.on_screen(&self.view)?;
            let moved = |point: Point| Point::new(point.x + x, point.y + y);
            Some(Rect::from_points(moved(text.min), moved(text.max)))
        });
        texts.reduce(|all, text| all.union(&text))
    }

    /// L'équipement qui suit celui-ci dans l'ordre où l'on lit, ou qui le précède.
    pub fn next_device(&self, id: &ObjectId, forward: bool) -> Option<ObjectId> {
        let place = self.place_in_order(id)?;
        let order = &self.plan.order;
        let device = |target: &Target| match target {
            Target::Device(_) => self.objects(*target).into_iter().next(),
            Target::Cable(_)
            | Target::Cables(_)
            | Target::Exit(_)
            | Target::Relation(_)
            | Target::Area(_)
            | Target::Note(_) => None,
        };
        if forward {
            order[place + 1..].iter().find_map(device)
        } else {
            order[..place].iter().rev().find_map(device)
        }
    }

    /// Le nom d'un objet, tel que le dit le lecteur d'écran.
    pub fn name(&self, id: &ObjectId) -> Option<String> {
        self.spoken(id, self.is_selected(id))
    }

    fn spoken(&self, id: &ObjectId, chosen: bool) -> Option<String> {
        if let Some(device) = self.sheet.device(id) {
            return Some(texts::spoken_device(device, chosen));
        }
        if let Some(area) = self.area(id) {
            let devices = self.sheet.devices().iter();
            let held = devices.filter(|device| area.holds(device.position)).count();
            return Some(area_texts::spoken(area, held, chosen));
        }
        if let Some(note) = self.note(id) {
            return Some(self.spoken_note(note, chosen));
        }
        if let Some(Target::Exit(rank)) = self.target_of(id) {
            return self.spoken_exit(rank, chosen);
        }
        if self.relation(id).is_some() {
            return self.spoken_relation(id, chosen);
        }
        let link = self.link(id)?;
        Some(texts::spoken_link(&self.document, link, chosen))
    }

    /// Entrée, ou Espace : choisit l'objet qui a le clavier. `also` : l'ajoute, ou le retire s'il était choisi.
    pub fn choose_current(&mut self, also: bool) {
        let Some(target) = self.current.as_ref().and_then(|id| self.target_of(id)) else {
            return;
        };
        let objects = self.objects(target);
        self.forget_start();
        if also {
            self.toggle(&objects);
        } else {
            self.select_only(objects);
        }
    }

    /// Le document vient de changer, et pas encore le plan. Si l'objet qui avait le clavier est parti, le suivant le prend, sinon
    /// le précédent : Tab repart de là.
    pub(super) fn keep_current(&mut self) {
        let Some(place) = self.current.as_ref().and_then(|id| self.place_in_order(id)) else {
            return;
        };
        let order = &self.plan.order;
        let mut near = order[place..].iter().chain(order[..place].iter().rev());
        self.current = near.find_map(|target| self.objects(*target).into_iter().next());
    }

    fn place_in_order(&self, id: &ObjectId) -> Option<usize> {
        let target = self.target_of(id)?;
        self.plan.order.iter().position(|other| *other == target)
    }

    /// Ce que désigne un identifiant dans le plan.
    fn target_of(&self, id: &ObjectId) -> Option<Target> {
        self.plan.target(id.as_str())
    }

    /// `None` si l'objet n'est plus dans le document.
    fn spot(&self, target: Target) -> Option<Spot> {
        self.spot_among(target, &HashMap::new())
    }

    /// La même chose. `held` : ce que contiennent les zones, si c'est déjà compté.
    fn spot_among(&self, target: Target, held: &HashMap<&ObjectId, usize>) -> Option<Spot> {
        let id = self.objects(target).into_iter().next()?;
        let chosen = self.is_selected(&id);
        let name = match (held.get(&id), self.area(&id)) {
            (Some(held), Some(area)) => area_texts::spoken(area, *held, chosen),
            _ => self.spoken(&id, chosen)?,
        };
        Some(Spot {
            name,
            chosen,
            place: self.place_of(target)?,
            id,
        })
    }

    /// La même chose, pour un objet que le plan ne montre pas encore. Un câble est alors à mi-chemin de ses équipements.
    fn late_spot(&self, id: &ObjectId) -> Option<Spot> {
        let place = if let Some(device) = self.sheet.device(id) {
            self.place_of_device(device)
        } else if let Some(area) = self.area(id) {
            self.place_of_area(area)
        } else if let Some(note) = self.note(id) {
            self.place_of_note(note)?
        } else {
            let (a, b) = match self.relation(id) {
                Some(own) => (&own.a, &own.b),
                None => {
                    let link = self.link(id)?;
                    (&link.a.device, &link.b.device)
                }
            };
            let center = |id| Some(self.place_of_device(self.sheet.device(id)?).center());
            let (a, b) = (center(a)?, center(b)?);
            let middle = Point::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
            Rect::square(middle, MIN_TARGET)
        };
        Some(Spot {
            id: id.clone(),
            name: self.name(id)?,
            chosen: self.is_selected(id),
            place,
        })
    }

    pub(super) fn place_of_device(&self, device: &Device) -> Rect {
        let mut center = Point::new(device.position.x, device.position.y);
        let moves = self.live().is_some_and(|live| live.touches(&device.id));
        if let Some(by) = self.dragged().filter(|_| moves) {
            center = Point::new(center.x + by.x, center.y + by.y);
        }
        let side = kyf_layout::side(device.size).max(MIN_TARGET / self.view.zoom);
        self.view.rect_to_screen(&Rect::square(center, side))
    }

    fn place_of(&self, target: Target) -> Option<Rect> {
        let shown = self.plan.document();
        match target {
            Target::Device(rank) => {
                let device = self.sheet.device(&shown.devices().get(rank)?.id)?;
                Some(self.place_of_device(device))
            }
            Target::Cable(rank) => {
                let link = shown.links().get(rank)?;
                let all = self.scene().items.iter().enumerate();
                let own = all.filter(|(item, _)| self.plan.ties.owner(*item) == Some(target));
                let own = own.map(|(_, item)| item);
                let live = self.live().filter(|live| live.touches(&link.id));
                let moving = live.into_iter().flat_map(|live| &live.moving().items);
                let moving = moving.filter(|item| *item.object == *link.id.as_str());
                let is_line = |shape: &Shape| matches!(shape, Shape::Path { .. } | Shape::Ring { .. });
                let place = |items: &mut dyn Iterator<Item = &Item>| {
                    let lines = items.filter(|item| is_line(&item.shape));
                    let places = lines.filter_map(|item| item.on_screen(&self.view));
                    places.reduce(|all, one| all.union(&one))
                };
                place(&mut moving.into_iter()).or_else(|| place(&mut own.into_iter()))
            }
            Target::Exit(rank) => self.place_of_exit(rank),
            Target::Relation(rank) => self.place_of_arc(rank),
            Target::Area(rank) => {
                let area = self.area(&shown.areas().get(rank)?.id)?;
                Some(self.place_of_area(area))
            }
            Target::Note(rank) => self.place_of_note(self.note(&shown.notes().get(rank)?.id)?),
            Target::Cables(_) => None,
        }
    }
}

/// Le plus petit décalage qui fait tenir une place dans une zone. Trop grande, c'est son début qui se voit.
fn slide((low, high): (f64, f64), (start, end): (f64, f64)) -> f64 {
    (end - high).min(0.0).max(start - low)
}
