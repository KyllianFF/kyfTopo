//! Poser des équipements à des places déjà calculées, sur une seule page.

use crate::{Refusal, Report, Transaction, device, shift, surface};
use kyf_model::{
    Area, Change, Device, Document, Extent, Link, MAX_COORDINATE, MAX_SIDE, MIN_SIDE, Note, ObjectId, Patch,
    Position, Presence, Relation, Trace,
};
use std::collections::HashMap;

/// Où est un équipement sur la page, et où il va.
type Move = (Position, Position);

pub fn plan(
    document: &Document,
    page: Option<&ObjectId>,
    places: &[(ObjectId, Position)],
    frames: &[(ObjectId, Position, Extent)],
    shifts: &[(ObjectId, Position)],
) -> Result<Transaction, Refusal> {
    let Some(rank) = document.page_rank(page) else {
        // Sans page dite, c'est la première : il y en a toujours une.
        return Err(Refusal::UnknownObject(
            page.cloned().unwrap_or_else(|| ObjectId::new("")),
        ));
    };
    let mut moves: HashMap<&ObjectId, Move> = HashMap::with_capacity(places.len());
    for (id, to) in places {
        let (_, device) = device(document, id)?;
        shift::readable(*to)?;
        // Un équipement qui n'est pas sur cette page n'y arrive pas.
        let Some(from) = document.place_on(device, rank) else {
            continue;
        };
        let inside = |place: f64| place.clamp(-MAX_COORDINATE, MAX_COORDINATE) + 0.0;
        let to = Position {
            x: inside(to.x),
            y: inside(to.y),
        };
        if !device.locked && from != to {
            moves.insert(&device.id, (from, to));
        }
    }
    let mut framed: HashMap<&ObjectId, (Position, Extent)> = HashMap::with_capacity(frames.len());
    for (id, at, size) in frames {
        if !document.areas().iter().any(|area| area.id == *id) {
            return Err(Refusal::UnknownObject(id.clone()));
        }
        shift::readable(*at)?;
        framed.insert(id, (*at, *size));
    }
    let mut slid: HashMap<&ObjectId, Position> = HashMap::with_capacity(shifts.len());
    for (id, by) in shifts {
        if !document.notes().iter().any(|note| note.id == *id) {
            return Err(Refusal::UnknownObject(id.clone()));
        }
        shift::readable(*by)?;
        slid.insert(id, *by);
    }
    let page = Page { document, rank };
    let links = page.links(&moves);
    let retraced = links.iter().filter(|(_, is_lost)| *is_lost).count();
    let relations = page.relations(&moves);
    let retraced_relations = relations.iter().filter(|(_, is_lost)| *is_lost).count();
    Ok(Transaction {
        patch: Patch {
            devices: page.devices(&moves),
            links: links.into_iter().map(|(change, _)| change).collect(),
            areas: page.areas(&moves, &framed),
            notes: page.notes(&slid),
            relations: relations.into_iter().map(|(change, _)| change).collect(),
            ..Patch::default()
        },
        report: Report {
            retraced,
            retraced_relations,
            ..Report::default()
        },
    })
}

/// La page où l'on pose.
struct Page<'a> {
    document: &'a Document,
    rank: usize,
}

impl Page<'_> {
    /// Vrai pour ce qui dit être sur cette page.
    fn is_here(&self, page: Option<&ObjectId>) -> bool {
        self.document.page_rank(page) == Some(self.rank)
    }

    fn devices(&self, moves: &HashMap<&ObjectId, Move>) -> Vec<Change<Device>> {
        let devices = self.document.devices().iter().enumerate();
        devices
            .filter_map(|(rank, device)| {
                let (_, to) = *moves.get(&device.id)?;
                let after = if self.is_here(device.page.as_ref()) {
                    Device {
                        position: to,
                        ..device.clone()
                    }
                } else {
                    let place = |own: &Presence| Presence {
                        position: if self.is_here(Some(&own.page)) {
                            to
                        } else {
                            own.position
                        },
                        ..own.clone()
                    };
                    Device {
                        elsewhere: device.elsewhere.iter().map(place).collect(),
                        ..device.clone()
                    }
                };
                Some(Change::replaced(rank, device.clone(), after))
            })
            .collect()
    }

    /// Les câbles pliés à la main. Si les deux bouts bougent d'autant, le tracé suit ; sinon ses coudes ne mènent plus nulle part, et il
    /// est à refaire : c'est le second de chaque paire.
    fn links(&self, moves: &HashMap<&ObjectId, Move>) -> Vec<(Change<Link>, bool)> {
        let links = self.document.links().iter().enumerate();
        links
            .filter_map(|(rank, link)| {
                let by = carried(moves, &link.a.device, &link.b.device)?;
                let (after, is_lost) = if self.is_here(link.page.as_ref()) {
                    retrace(link, by)?
                } else {
                    let at = link
                        .elsewhere
                        .iter()
                        .position(|own| self.is_here(Some(&own.page)))?;
                    let own = link.elsewhere.get(at)?;
                    let (traced, is_lost) = retrace(&with(link, own), by)?;
                    let mut after = link.clone();
                    if is_lost {
                        after.elsewhere.remove(at);
                    } else if let Some(own) = after.elsewhere.get_mut(at) {
                        (own.waypoints, own.landing) = (traced.waypoints, traced.landing);
                    }
                    (after, is_lost)
                };
                Some((Change::replaced(rank, link.clone(), after), is_lost))
            })
            .collect()
    }

    /// Les relations pliées, comme les câbles : le second de chaque paire dit que les coudes sont perdus.
    fn relations(&self, moves: &HashMap<&ObjectId, Move>) -> Vec<(Change<Relation>, bool)> {
        let relations = self.document.relations().iter().enumerate();
        relations
            .filter_map(|(rank, relation)| {
                let by = carried(moves, &relation.a, &relation.b)?;
                let moved = |points: &[Position]| -> Vec<Position> {
                    let points = points.iter().filter(|_| by.is_some());
                    points
                        .map(|point| shift::place(*point, by.unwrap_or_default()))
                        .collect()
                };
                let mut after = relation.clone();
                let is_bent;
                if self.is_here(relation.page.as_ref()) {
                    is_bent = !relation.waypoints.is_empty();
                    after.waypoints = moved(&relation.waypoints);
                } else {
                    let at = relation
                        .elsewhere
                        .iter()
                        .position(|own| self.is_here(Some(&own.page)))?;
                    let own = after.elsewhere.get_mut(at)?;
                    is_bent = !own.waypoints.is_empty();
                    own.waypoints = moved(&own.waypoints);
                    if own.waypoints.is_empty() {
                        after.elsewhere.remove(at);
                    }
                }
                let is_lost = is_bent && by.is_none();
                (after != *relation).then(|| (Change::replaced(rank, relation.clone(), after), is_lost))
            })
            .collect()
    }

    fn notes(&self, slid: &HashMap<&ObjectId, Position>) -> Vec<Change<Note>> {
        let notes = self.document.notes().iter().enumerate();
        let notes = notes.filter(|(_, note)| self.is_here(note.page.as_ref()));
        notes
            .filter_map(|(rank, note)| {
                let after = shift::note(note, *slid.get(&note.id)?);
                (after != *note).then(|| Change::replaced(rank, note.clone(), after))
            })
            .collect()
    }

    /// Les zones suivent leurs équipements, avec les mêmes marges autour d'eux, et autour des zones qu'elles contiennent. Une zone
    /// verrouillée reste, une zone vide aussi.
    fn areas(
        &self,
        moves: &HashMap<&ObjectId, Move>,
        framed: &HashMap<&ObjectId, (Position, Extent)>,
    ) -> Vec<Change<Area>> {
        let areas = self.document.areas().iter().enumerate();
        let mut areas: Vec<(usize, &Area)> = areas
            .filter(|(_, area)| self.is_here(area.page.as_ref()))
            .collect();
        // Les plus petites d'abord : ce qui les contient les suit.
        areas.sort_by(|(_, one), (_, other)| surface(one).total_cmp(&surface(other)));
        let devices = self.document.devices().iter().filter_map(|device| {
            let from = self.document.place_on(device, self.rank)?;
            let to = moves.get(&device.id).map_or(from, |(_, to)| *to);
            Some((from, to))
        });
        let devices: Vec<Move> = devices.collect();
        let mut changes = Vec::new();
        // Celles qui ne sont pas vides, et où elles vont.
        let mut followed: Vec<(&Area, Area)> = Vec::new();
        for (rank, area) in areas {
            let places = devices.iter().filter(|(from, _)| area.holds(*from));
            let places: Vec<Move> = places.copied().collect();
            if places.is_empty() {
                continue;
            }
            let stays = area.locked || places.iter().all(|(from, to)| from == to);
            let after = if let Some((at, size)) = framed.get(&area.id).filter(|_| !area.locked) {
                framed_as(area, *at, *size)
            } else if stays {
                area.clone()
            } else {
                let inner = followed.iter().filter(|(own, _)| surrounds(area, own));
                // Deux coins de chacune : elles tiennent encore dedans.
                let corners = inner
                    .flat_map(|(from, to)| [-0.5, 0.5].map(|half| (corner(from, half), corner(to, half))));
                let corners: Vec<Move> = corners.collect();
                let side = |own: fn(&Position) -> f64, middle: f64, side: f64| {
                    follow([&places, &corners], middle, side, own)
                };
                let (x, width) = side(|at| at.x, area.position.x, area.size.width);
                let (y, height) = side(|at| at.y, area.position.y, area.size.height);
                Area {
                    position: Position { x, y },
                    size: Extent { width, height },
                    ..area.clone()
                }
            };
            if after != *area {
                changes.push(Change::replaced(rank, area.clone(), after.clone()));
            }
            followed.push((area, after));
        }
        changes.sort_by_key(|change| change.before.as_ref().map(|(rank, _)| *rank));
        changes
    }
}

/// Cette zone, avec ce cadre ramené dans les bornes du plan.
fn framed_as(area: &Area, at: Position, size: Extent) -> Area {
    let exact = |value: f64| (value * 1e6).round() / 1e6 + 0.0;
    let place = |value: f64| exact(value).clamp(-MAX_COORDINATE, MAX_COORDINATE);
    let side = |value: f64, old: f64| {
        if value.is_finite() {
            exact(value).clamp(MIN_SIDE, MAX_SIDE)
        } else {
            old
        }
    };
    Area {
        position: Position {
            x: place(at.x),
            y: place(at.y),
        },
        size: Extent {
            width: side(size.width, area.size.width),
            height: side(size.height, area.size.height),
        },
        ..area.clone()
    }
}

/// Un coin d'une zone : en haut à gauche pour `-0.5`, en bas à droite pour `0.5`.
fn corner(area: &Area, half: f64) -> Position {
    Position {
        x: area.position.x + half * area.size.width,
        y: area.position.y + half * area.size.height,
    }
}

/// Vrai si la seconde zone est tout entière dans la première.
fn surrounds(outer: &Area, inner: &Area) -> bool {
    outer.holds(corner(inner, -0.5)) && outer.holds(corner(inner, 0.5))
}

/// Le nouveau milieu d'une zone et son côté, dans un sens. Ce qui la séparait de ses équipements du bord reste, et ce qui la séparait des
/// zones qu'elle contient aussi.
fn follow(held: [&[Move]; 2], middle: f64, side: f64, own: fn(&Position) -> f64) -> (f64, f64) {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for places in held.into_iter().filter(|places| !places.is_empty()) {
        let bounds = |of: fn(&Move) -> &Position| {
            let places = places.iter().map(|one| own(of(one)));
            places.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), place| {
                (low.min(place), high.max(place))
            })
        };
        let (before, after) = (bounds(|(from, _)| from), bounds(|(_, to)| to));
        low = low.min(after.0 - (before.0 - (middle - side / 2.0)));
        high = high.max(after.1 + (middle + side / 2.0 - before.1));
    }
    let exact = |place: f64| (place * 1e6).round() / 1e6 + 0.0;
    (
        exact(f64::midpoint(low, high)).clamp(-MAX_COORDINATE, MAX_COORDINATE),
        exact(high - low).clamp(MIN_SIDE, MAX_SIDE),
    )
}

/// De combien bouge ce qui relie ces deux équipements : `None` si rien ne bouge, `Some(None)` si chacun va de son côté.
fn carried(moves: &HashMap<&ObjectId, Move>, a: &ObjectId, b: &ObjectId) -> Option<Option<Position>> {
    let by = |id: &ObjectId| moves.get(id).map(|(from, to)| shift::between(*from, *to));
    match (by(a), by(b)) {
        (None, None) => None,
        (one, other) => Some(one.filter(|_| one == other)),
    }
}

/// Le câble avec ce tracé, d'une autre page, à la place du sien.
fn with(link: &Link, trace: &Trace) -> Link {
    Link {
        waypoints: trace.waypoints.clone(),
        landing: trace.landing,
        bend: trace.bend,
        ..link.clone()
    }
}

/// Le câble une fois ses bouts déplacés, et vrai si son tracé est à refaire. `None` : il n'a rien fait à la main, ou rien n'y change.
fn retrace(link: &Link, by: Option<Position>) -> Option<(Link, bool)> {
    let is_bare = link.waypoints.is_empty() && link.landing.is_none() && link.bend.is_none();
    match by {
        _ if is_bare => None,
        Some(by) => {
            let after = shift::route(link, by);
            (after != *link).then_some((after, false))
        }
        None => Some((
            Link {
                waypoints: Vec::new(),
                landing: None,
                bend: None,
                ..link.clone()
            },
            true,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, History, Ids, plan as planned};
    use kyf_model::{CableShape, Landing, Medium, Page as Sheet, RelationKind};
    use std::sync::Arc;

    fn id(text: &str) -> ObjectId {
        ObjectId::new(text)
    }

    fn at(x: f64, y: f64) -> Position {
        Position { x, y }
    }

    fn link(name: &str, a: &str, b: &str) -> Link {
        Link {
            waypoints: vec![at(50.0, 50.0)],
            landing: Some(Landing::Vertical(50.0)),
            bend: Some(12.0),
            ..Link::new(id(name), id(a), id(b), Medium::Copper)
        }
    }

    fn document() -> Document {
        let device = |name: &str, x, y| Device::new(id(name), "switch", name, at(x, y));
        let devices = vec![
            device("a", 0.0, 0.0),
            device("b", 100.0, 0.0),
            device("c", 200.0, 0.0),
            device("loin", 900.0, 900.0),
        ];
        Document::new("Essai", devices, vec![link("ab", "a", "b"), link("bc", "b", "c")]).unwrap()
    }

    fn place(document: &Document, page: Option<&str>, places: &[(&str, f64, f64)]) -> Transaction {
        let command = Command::Place {
            page: page.map(id),
            places: places.iter().map(|(name, x, y)| (id(name), at(*x, *y))).collect(),
            areas: Vec::new(),
            notes: Vec::new(),
            shape: None,
        };
        planned(document, &command, &mut Ids::seeded(1)).unwrap()
    }

    #[test]
    fn un_cable_plie_suit_ses_deux_bouts_ou_se_retrace() {
        let document = document();
        let done = place(&document, None, &[("a", 10.0, 20.0), ("b", 110.0, 20.0)]);
        assert_eq!(done.report.retraced, 1);
        let after = document.apply(&done.patch).unwrap();
        assert_eq!(after.links()[0].waypoints, [at(60.0, 70.0)]);
        assert_eq!(after.links()[0].landing, Some(Landing::Vertical(60.0)));
        assert_eq!(after.links()[0].bend, Some(12.0));
        // « c » est resté : le second câble perd ses coudes.
        let bare = Link::new(id("bc"), id("b"), id("c"), Medium::Copper);
        assert_eq!(after.links()[1], bare);
        // Un seul pas rend tout.
        let mut history: History = History::default();
        history.push(done.patch);
        assert_eq!(history.undo(&after).unwrap().unwrap().document, document);
    }

    /// Une note va où on le dit, avec sa pointe, et seulement sur la page rangée. Un seul pas rend tout.
    #[test]
    fn une_note_bouge_avec_sa_pointe_et_seulement_sur_cette_page() {
        use kyf_model::NoteKind;
        let note = |name: &str, page: &str| Note {
            page: Some(id(page)),
            tip: Some(at(40.0, 40.0)),
            ..Note::new(id(name), NoteKind::Arrow, "", at(0.0, 0.0))
        };
        let pages = ["p1", "p2"].map(|name| Sheet {
            id: id(name),
            name: name.to_owned(),
        });
        let document = Document::paged("Essai", pages.into(), Vec::new(), Vec::new()).unwrap();
        let document = document.with_notes(vec![note("ici", "p2"), note("ailleurs", "p1")]);
        let document = document.unwrap();
        let by = |names: &[&str]| Command::Place {
            page: Some(id("p2")),
            places: Vec::new(),
            areas: Vec::new(),
            notes: names.iter().map(|name| (id(name), at(5.0, -7.5))).collect(),
            shape: None,
        };
        let done = planned(&document, &by(&["ici", "ailleurs"]), &mut Ids::seeded(1)).unwrap();
        let after = document.apply(&done.patch).unwrap();
        assert_eq!(after.notes()[0].position, at(5.0, -7.5));
        assert_eq!(after.notes()[0].tip, Some(at(45.0, 32.5)));
        assert_eq!(after.notes()[1], document.notes()[1]);
        assert_eq!(after.apply(&done.patch.reversed()).unwrap(), document);
        let refused = planned(&document, &by(&["inconnue"]), &mut Ids::seeded(1));
        assert_eq!(refused, Err(Refusal::UnknownObject(id("inconnue"))));
    }

    /// Les places et la forme des câbles, d'un seul pas.
    #[test]
    fn la_forme_des_cables_change_du_meme_pas() {
        let document = document();
        let command = Command::Place {
            page: None,
            places: vec![(id("loin"), at(500.0, 0.0))],
            areas: Vec::new(),
            notes: Vec::new(),
            shape: Some(CableShape::Angled),
        };
        let done = planned(&document, &command, &mut Ids::seeded(1)).unwrap();
        let after = document.apply(&done.patch).unwrap();
        assert_eq!(after.cabling().shape, CableShape::Angled);
        assert_eq!(after.device(&id("loin")).unwrap().position, at(500.0, 0.0));
        let mut history: History = History::default();
        history.push(done.patch);
        assert_eq!(history.undo(&after).unwrap().unwrap().document, document);
        assert!(!history.can_undo());
    }

    #[test]
    fn un_verrouille_ou_une_meme_place_ne_change_rien() {
        let mut devices = document().devices().to_vec();
        devices[0].locked = true;
        let document = Document::new("Essai", devices, vec![link("ab", "a", "b")]).unwrap();
        let done = place(&document, None, &[("a", 10.0, 20.0), ("b", 100.0, 0.0)]);
        assert!(done.patch.is_empty() && done.report.retraced == 0);
    }

    #[test]
    fn une_place_illisible_ou_un_inconnu_est_refuse() {
        let refusal = |page: Option<&str>, name: &str, x: f64| {
            let command = Command::Place {
                page: page.map(id),
                places: vec![(id(name), at(x, 0.0))],
                areas: Vec::new(),
                notes: Vec::new(),
                shape: None,
            };
            planned(&document(), &command, &mut Ids::seeded(1)).unwrap_err()
        };
        assert_eq!(refusal(None, "a", f64::NAN), Refusal::InvalidShift);
        assert_eq!(refusal(None, "absent", 0.0), Refusal::UnknownObject(id("absent")));
        assert_eq!(
            refusal(Some("absente"), "a", 0.0),
            Refusal::UnknownObject(id("absente"))
        );
    }

    #[test]
    fn une_zone_suit_ses_equipements_avec_les_memes_marges() {
        let area = |name: &str, x, y, width, height| Area::new(id(name), at(x, y), Extent { width, height });
        let locked = Area {
            locked: true,
            ..area("tenue", 50.0, 0.0, 200.0, 100.0)
        };
        // 50 à gauche de « a », 30 à droite de « b », 40 au-dessus, 60 au-dessous.
        let areas = vec![
            area("dmz", 40.0, 10.0, 180.0, 100.0),
            locked,
            area("vide", 500.0, 500.0, 50.0, 50.0),
        ];
        let document = document().with_areas(areas).unwrap();
        let done = place(&document, None, &[("a", 1_000.0, 0.0), ("b", 1_300.0, 200.0)]);
        let after = document.apply(&done.patch).unwrap();
        let dmz = &after.areas()[0];
        assert_eq!(
            (dmz.position, dmz.size),
            (
                at(1_140.0, 110.0),
                Extent {
                    width: 380.0,
                    height: 300.0
                }
            )
        );
        assert_eq!(after.areas()[1..], document.areas()[1..]);
    }

    /// La salle tient toujours dans le site, à la même distance de son bord, même si ce n'est plus elle qui est au bout.
    #[test]
    fn une_zone_suit_aussi_celles_qu_elle_contient() {
        let area = |name: &str, x, y, width, height| Area::new(id(name), at(x, y), Extent { width, height });
        let areas = vec![
            area("site", 100.0, 0.0, 500.0, 300.0),
            area("salle", 0.0, 0.0, 260.0, 240.0),
        ];
        let document = document().with_areas(areas).unwrap();
        let done = place(&document, None, &[("a", 800.0, 0.0), ("c", 300.0, 0.0)]);
        let after = document.apply(&done.patch).unwrap();
        let [site, room] = after.areas() else {
            panic!("deux zones");
        };
        assert_eq!((room.position.x, room.size.width), (400.0, 860.0));
        assert!(surrounds(site, room));
        let right = |area: &Area| area.position.x + area.size.width / 2.0;
        assert_eq!(right(site) - right(room), 220.0);
    }

    #[test]
    fn seule_la_page_dite_change() {
        let base = document();
        let mut devices = base.devices().to_vec();
        for device in &mut devices[..3] {
            device.elsewhere = vec![Presence {
                page: id("p2"),
                position: at(5.0, 5.0),
            }];
        }
        let mut links = base.links().to_vec();
        links[0].elsewhere = vec![Trace {
            page: id("p2"),
            waypoints: vec![at(7.0, 7.0)],
            landing: None,
            bend: None,
        }];
        let pages = ["p1", "p2"].map(|page| Sheet {
            id: id(page),
            name: String::new(),
        });
        let relation = Relation {
            waypoints: vec![at(1.0, 1.0)],
            ..Relation::new(id("r"), RelationKind::Vpn, id("a"), id("c"))
        };
        let document = Document::paged("Essai", pages.to_vec(), devices, links).unwrap();
        let document = document.with_relations(vec![relation]).unwrap();
        // « loin » n'est pas sur la seconde page : il n'y arrive pas.
        let done = place(&document, Some("p2"), &[("a", 300.0, 5.0), ("loin", 0.0, 0.0)]);
        assert_eq!(done.report.retraced, 1);
        let after = Arc::new(document.apply(&done.patch).unwrap());
        let before = Arc::new(document);
        assert_eq!(after.on_page(0).devices(), before.on_page(0).devices());
        assert_eq!(after.on_page(0).links(), before.on_page(0).links());
        assert_eq!(after.relations(), before.relations());
        assert_eq!(after.devices()[0].elsewhere[0].position, at(300.0, 5.0));
        assert!(after.links()[0].elsewhere.is_empty());
        // Sur la première, la relation perd ses points.
        let done = place(&before, None, &[("a", 300.0, 5.0)]);
        assert!(
            before.apply(&done.patch).unwrap().relations()[0]
                .waypoints
                .is_empty()
        );
    }
}
