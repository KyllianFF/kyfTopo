//! Des octets au document.

use crate::archive::{self, Found};
use crate::details;
use crate::error::FormatError;
use crate::images;
use crate::json::{List, Object, Place};
use crate::kept::{Kept, Opened as Open, Room};
use crate::manifest::Manifest;
use crate::words::Word;
use crate::{
    Access, MAX_DOCUMENT, MAX_ELSEWHERE, MAX_KEPT, MAX_KEPT_COUNT, MAX_KEPT_ENTRIES, MAX_MANIFEST,
    MAX_RECOVERY, MIMETYPE, Opened, PROTECTED, Route, RouteShape, Routes, entry, manifest,
};
use kyf_model::{
    Aggregate, Area, Cabling, Color, Counted, Course, Device, Document, End, Extent, ImageName, Interface,
    LabelSettings, Landing, Link, MAX_INTERFACES, MAX_MEMBERS, MAX_OBJECTS, MAX_PAGES, MAX_TRACES, MAX_VLANS,
    MAX_WAYPOINTS, Medium, ModelError, Note, NoteKind, ObjectId, Page, PortVlans, Position, Presence,
    Relation, RelationKind, Speed, Trace, Vlan, VlanId, VlanList,
};
use serde_json::value::RawValue;
use std::collections::HashMap;

fn find<'a, 'b>(entries: &'b [Found<'a>], name: &'static str) -> Result<&'b Found<'a>, FormatError> {
    let found = entries.iter().find(|entry| entry.name == name);
    found.ok_or(FormatError::MissingEntry(name))
}

/// Le texte d'une entrée, de `most` octets au plus.
fn content(entries: &[Found], name: &'static str, most: usize) -> Result<String, FormatError> {
    String::from_utf8(find(entries, name)?.read(name, most)?).map_err(|error| {
        let valid = &error.as_bytes()[..error.utf8_error().valid_up_to()];
        let line = valid.iter().rposition(|byte| *byte == b'\n');
        FormatError::Json {
            entry: name,
            line: valid.iter().filter(|byte| **byte == b'\n').count() + 1,
            column: valid.len() - line.map_or(0, |at| at + 1) + 1,
        }
    })
}

/// Lit d'abord ce qu'est le fichier : cela ne change dans aucun format. Un défaut du reste ne compte que si cette version sait le
/// juger.
pub fn read(bytes: &[u8]) -> Result<Opened, FormatError> {
    let archive = archive::open(bytes)?;
    let mimetype = find(&archive.entries, entry::MIMETYPE).map_err(|_| FormatError::NotKyftopo)?;
    if mimetype.size > PROTECTED.len() {
        return Err(FormatError::NotKyftopo);
    }
    match mimetype.read(entry::MIMETYPE, PROTECTED.len())? {
        own if own == MIMETYPE.as_bytes() => {}
        own if own == PROTECTED.as_bytes() => return Err(FormatError::Protected),
        _ => return Err(FormatError::NotKyftopo),
    }
    let manifest = manifest::read(&content(&archive.entries, entry::MANIFEST, MAX_MANIFEST)?)?;
    let newer = manifest.newer.clone();
    let opened = match archive.fault {
        Some(fault) => Err(fault),
        None => schema(&archive.entries, manifest),
    };
    opened.map_err(|error| match newer {
        // Il n'est pas abîmé : c'est cette version qui est trop ancienne.
        Some(newer) => FormatError::Newer(newer),
        None => error,
    })
}

/// Le schéma et ce qui l'accompagne.
fn schema(entries: &[Found], manifest: Manifest) -> Result<Opened, FormatError> {
    let text = content(entries, entry::DOCUMENT, MAX_DOCUMENT)?;
    let mut reader = Reader::default();
    let document = reader.document(&manifest::upgrade(&text, manifest.format)?)?;
    let mut kept = reader.kept;
    let mut is_full = reader.room.is_full || manifest.is_full;
    kept.manifest = manifest.extra;

    let others = entries.iter().filter(|found| !entry::ALL.contains(&found.name));
    let others: Vec<&Found> = others.collect();
    is_full |= others.len() > MAX_KEPT_COUNT;
    is_full |= others.iter().map(|found| found.size).sum::<usize>() > MAX_KEPT_ENTRIES;
    let cited = images::cited(&document);
    for found in others {
        // Contrôlée même si elle ne se garde pas : une copie à l'octet ne doit pas passer pour bonne.
        let own = found.keep()?;
        if is_full {
            continue;
        }
        // Une image que rien ne cite est une entrée inconnue : une version plus récente s'en sert peut-être.
        match ImageName::parse(found.name).filter(|name| cited.contains(name)) {
            Some(name) => {
                kept.images.insert(name, own);
            }
            None => kept.entries.push(own),
        }
    }
    // Illisible ou trop grosse, elle manque : elle n'empêche pas d'ouvrir un schéma ordinaire.
    let recovery = find(entries, entry::RECOVERY).and_then(|found| found.read(entry::RECOVERY, MAX_RECOVERY));
    let access = match manifest.newer {
        Some(newer) => Access::Newer(newer),
        None if is_full => Access::TooMuchUnknown,
        None => Access::Write,
    };
    kept.is_locked = access != Access::Write;
    Ok(Opened {
        document,
        kept,
        routes: reader.routes,
        access,
        format: manifest.format,
        recovery: recovery.ok(),
    })
}

/// Lit un objet d'une liste, et rend son identifiant.
type Item<T> = fn(&mut Reader, &mut Open) -> Result<(ObjectId, T), FormatError>;
/// Lit ce que cet objet a sur une autre page, de ce rang. `None` : rien que le document retienne.
type Aside<T> = fn(&mut Reader, &mut Open, &ObjectId, (usize, ObjectId)) -> Result<Option<T>, FormatError>;

/// Les points de passage, le palier et la courbure d'un câble.
type Path = (Vec<Position>, Option<Landing>, Option<f64>);

struct Reader {
    kept: Kept,
    room: Room,
    routes: Routes,
    /// Le rang de chaque page.
    pages: HashMap<ObjectId, usize>,
    /// Ce qui se compte sur tout le document, avant de remplir la mémoire.
    ports: usize,
    points: usize,
    presences: usize,
    traces: usize,
    /// Les lignes de tous les `elsewhere`, vides ou non.
    elsewhere: usize,
    /// Les routes d'une autre page que celle de leur câble.
    recalled: usize,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            kept: Kept::default(),
            room: Room::new(MAX_KEPT),
            routes: Routes::new(),
            pages: HashMap::new(),
            ports: 0,
            points: 0,
            presences: 0,
            traces: 0,
            elsewhere: 0,
            recalled: 0,
        }
    }
}

/// Ajoute à un compte, et refuse s'il dépasse ce qu'un document peut en avoir.
fn count(total: &mut usize, more: usize, what: Counted) -> Result<(), FormatError> {
    *total = total.saturating_add(more);
    if *total > what.most() {
        return Err(ModelError::TooMany(what).into());
    }
    Ok(())
}

impl Reader {
    fn document(&mut self, text: &str) -> Result<Document, FormatError> {
        let mut root = Open::new(Object::entry(entry::DOCUMENT, text)?);
        let title: String = root.object.read("title")?.unwrap_or_default();
        let cabling = self.cabling(&mut root)?;
        let description: String = root.object.read("description")?.unwrap_or_default();
        let view = root.word("view")?.unwrap_or_default();
        let labels = self.labels(&mut root)?;
        let vlans = self.all::<_, MAX_VLANS>(&mut root, "vlans", Self::vlan)?;
        let pages = self.all::<_, MAX_PAGES>(&mut root, "pages", Self::page)?;
        let ranks = pages.iter().enumerate();
        self.pages = ranks.map(|(rank, page)| (page.id.clone(), rank)).collect();
        let devices = self.all::<_, MAX_OBJECTS>(&mut root, "devices", Self::device)?;
        let links = self.all::<_, MAX_OBJECTS>(&mut root, "links", Self::link)?;
        let aggregates = self.all::<_, MAX_OBJECTS>(&mut root, "aggregates", Self::aggregate)?;
        let areas = self.all::<_, MAX_OBJECTS>(&mut root, "areas", Self::area)?;
        let notes = self.all::<_, MAX_OBJECTS>(&mut root, "notes", Self::note)?;
        let relations = self.all::<_, MAX_OBJECTS>(&mut root, "relations", Self::relation)?;
        let ignored = details::ignored(&mut root, &mut self.room)?;
        self.kept.root = root.finish(&mut self.room)?;
        let document = Document::paged(title, pages, devices, links)?
            .with_aggregates(aggregates)?
            .with_vlans(vlans)?
            .with_areas(areas)?
            .with_notes(notes)?
            .with_relations(relations)?
            .with_description(description)?
            .with_ignored(ignored)?;
        self.forget_lost(&document);
        Ok(document.with_cabling(cabling).with_labels(labels).with_view(view))
    }

    /// Une route hors de la page de son câble ne se retient que s'il y a un tracé, ou s'y dessine : sinon elle ne se réécrirait pas.
    fn forget_lost(&mut self, document: &Document) {
        if self.recalled == 0 {
            return;
        }
        let links: HashMap<&ObjectId, &Link> = document.links().iter().map(|link| (&link.id, link)).collect();
        self.routes.retain(|page, id| {
            links.get(id).is_some_and(|link| {
                let here = document.pages().get(page).map(|page| &page.id);
                document.page_rank(link.page.as_ref()) == Some(page)
                    || link.elsewhere.iter().any(|trace| Some(&trace.page) == here)
                    || document.shows(link, page)
            })
        });
    }

    /// Une liste d'objets.
    fn all<T, const MAX: usize>(
        &mut self,
        root: &mut Open,
        key: &'static str,
        read: Item<T>,
    ) -> Result<Vec<T>, FormatError> {
        let raws: Vec<&RawValue> = root.object.list::<_, MAX>(key)?;
        let mut all = Vec::with_capacity(raws.len());
        for (rank, raw) in raws.into_iter().enumerate() {
            let mut opened = Open::new(Object::nested(raw, Place::Item(key, rank))?);
            let (id, value) = read(self, &mut opened)?;
            let extra = opened.finish(&mut self.room)?;
            if !extra.is_empty() {
                self.kept.objects.insert(id, extra);
            }
            all.push(value);
        }
        Ok(all)
    }

    fn cabling(&mut self, root: &mut Open) -> Result<Cabling, FormatError> {
        let Some(raw) = root.object.raw("cabling") else {
            return Ok(Cabling::default());
        };
        let mut own = Open::new(Object::nested(raw, Place::Within(entry::DOCUMENT, "cabling"))?);
        let cabling = Cabling {
            shape: own.word("shape")?.unwrap_or_default(),
            combed: own.object.read("combed")?.unwrap_or_default(),
        };
        self.kept.cabling = own.finish(&mut self.room)?;
        Ok(cabling)
    }

    fn labels(&mut self, root: &mut Open) -> Result<LabelSettings, FormatError> {
        let usual = LabelSettings::default();
        let Some(raw) = root.object.raw("labels") else {
            return Ok(usual);
        };
        let mut own = Open::new(Object::nested(raw, Place::Within(entry::DOCUMENT, "labels"))?);
        let labels = LabelSettings {
            ports: own.object.read("ports")?.unwrap_or(usual.ports),
            vlans: own.word("vlans")?.unwrap_or(usual.vlans),
            addresses: own.object.read("addresses")?.unwrap_or(usual.addresses),
            bundle_speeds: own.object.read("bundleSpeeds")?.unwrap_or(usual.bundle_speeds),
            compact: own.object.read("compact")?.unwrap_or(usual.compact),
        };
        self.kept.labels = own.finish(&mut self.room)?;
        Ok(labels)
    }

    fn vlan(&mut self, own: &mut Open) -> Result<(ObjectId, Vlan), FormatError> {
        let id = id(own)?;
        let vlan = Vlan {
            id: id.clone(),
            number: vlan_id(own, "number")?.ok_or_else(|| own.object.invalid("number"))?,
            name: own.object.read("name")?.unwrap_or_default(),
            color: color(own)?,
            details: details::vlan(own)?,
        };
        Ok((id, vlan))
    }

    fn area(&mut self, own: &mut Open) -> Result<(ObjectId, Area), FormatError> {
        let id = id(own)?;
        let size = extent(own)?.ok_or_else(|| own.object.invalid("size"))?;
        let mut area = Area::new(id.clone(), place(own, "at")?, size);
        area.page = page(own)?;
        area.kind = own.word("kind")?.unwrap_or_default();
        area.shape = own.word("shape")?.unwrap_or_default();
        area.name = own.object.read("name")?.unwrap_or_default();
        area.color = color(own)?;
        area.locked = own.object.read("locked")?.unwrap_or_default();
        area.group = group(own)?;
        Ok((id, area))
    }

    fn note(&mut self, own: &mut Open) -> Result<(ObjectId, Note), FormatError> {
        let id = id(own)?;
        let kind: Option<NoteKind> = own.word("kind")?;
        let text: Option<String> = own.object.read("text")?;
        let at = place(own, "at")?;
        let mut note = Note::new(id.clone(), kind.unwrap_or_default(), text.unwrap_or_default(), at);
        note.page = page(own)?;
        note.size = extent(own)?;
        let tip: Option<[f64; 2]> = own.object.read("to")?;
        note.tip = tip.map(|[x, y]| Position { x, y });
        note.angle = own.object.read("angle")?.unwrap_or_default();
        note.color = color(own)?;
        note.image = own.image()?;
        note.group = group(own)?;
        Ok((id, note))
    }

    fn relation(&mut self, own: &mut Open) -> Result<(ObjectId, Relation), FormatError> {
        let id = id(own)?;
        let kind: Option<RelationKind> = own.word("kind")?;
        let (a, b): (String, String) = (own.object.need("a")?, own.object.need("b")?);
        let ends = (ObjectId::new(a), ObjectId::new(b));
        let mut relation = Relation::new(id.clone(), kind.unwrap_or_default(), ends.0, ends.1);
        relation.name = own.object.read("name")?.unwrap_or_default();
        relation.page = page(own)?;
        let home = self.rank(&id, relation.page.as_ref())?;
        relation.waypoints = self.waypoints(own)?;
        relation.elsewhere = self.elsewhere(own, &id, home, Self::course)?;
        relation.status = own.word("status")?.unwrap_or_default();
        Ok((id, relation))
    }

    fn course(
        &mut self,
        own: &mut Open,
        _: &ObjectId,
        (_, page): (usize, ObjectId),
    ) -> Result<Option<Course>, FormatError> {
        let waypoints = self.waypoints(own)?;
        if waypoints.is_empty() {
            return Ok(None);
        }
        count(&mut self.traces, 1, Counted::Traces)?;
        Ok(Some(Course { page, waypoints }))
    }

    fn page(&mut self, own: &mut Open) -> Result<(ObjectId, Page), FormatError> {
        let id = id(own)?;
        let page = Page {
            id: id.clone(),
            name: own.object.read("name")?.unwrap_or_default(),
        };
        Ok((id, page))
    }

    /// Le rang de la page qu'un objet cite ; sans page, la première.
    fn rank(&self, object: &ObjectId, page: Option<&ObjectId>) -> Result<usize, FormatError> {
        let Some(page) = page else { return Ok(0) };
        let missing = || ModelError::MissingPage {
            object: object.clone(),
            page: page.clone(),
        };
        Ok(*self.pages.get(page).ok_or_else(missing)?)
    }

    /// Ce que l'objet `id`, de la page `home`, a sur les autres.
    fn elsewhere<T>(
        &mut self,
        own: &mut Open,
        id: &ObjectId,
        home: usize,
        read: Aside<T>,
    ) -> Result<Vec<T>, FormatError> {
        let raws: Vec<&RawValue> = own.object.list::<_, MAX_PAGES>("elsewhere")?;
        if raws.is_empty() {
            return Ok(Vec::new());
        }
        self.elsewhere += raws.len();
        if self.elsewhere > MAX_ELSEWHERE {
            return Err(FormatError::TooMany {
                object: entry::DOCUMENT.to_owned(),
                field: "elsewhere",
                most: MAX_ELSEWHERE,
            });
        }
        let mut seen = [false; MAX_PAGES];
        let mut is_new = |rank: usize| {
            seen.get_mut(rank)
                .is_some_and(|seen| !std::mem::replace(seen, true))
        };
        is_new(home);
        let mut all = Vec::new();
        for raw in raws {
            let mut opened = Open::new(Object::nested(raw, Place::Within(id.as_str(), "elsewhere"))?);
            let page: String = opened.object.need("page")?;
            opened.object.name(&page);
            let page = ObjectId::new(page);
            let rank = self.rank(id, Some(&page))?;
            if !is_new(rank) {
                return Err(ModelError::InvalidPresence(id.clone()).into());
            }
            all.extend(read(self, &mut opened, id, (rank, page.clone()))?);
            let extra = opened.finish(&mut self.room)?;
            if !extra.is_empty() {
                self.room.take_page(&page);
                let kept = self.kept.elsewhere.entry(id.clone()).or_default();
                kept.insert(page, extra);
            }
        }
        Ok(all)
    }

    fn presence(
        &mut self,
        own: &mut Open,
        _: &ObjectId,
        (_, page): (usize, ObjectId),
    ) -> Result<Option<Presence>, FormatError> {
        count(&mut self.presences, 1, Counted::Presences)?;
        let position = place(own, "at")?;
        Ok(Some(Presence { page, position }))
    }

    fn device(&mut self, own: &mut Open) -> Result<(ObjectId, Device), FormatError> {
        let id = id(own)?;
        let kind: String = own.object.need("kind")?;
        let name: String = own.object.read("name")?.unwrap_or_default();
        let mut device = Device::new(id.clone(), kind, name, place(own, "at")?);
        count(&mut self.presences, 1, Counted::Presences)?;
        device.page = page(own)?;
        let home = self.rank(&id, device.page.as_ref())?;
        device.elsewhere = self.elsewhere(own, &id, home, Self::presence)?;
        device.size = own.word("size")?.unwrap_or_default();
        device.address = own.object.read("address")?;
        device.locked = own.object.read("locked")?.unwrap_or_default();
        device.group = group(own)?;
        device.details = details::device(own, &id, &mut self.room)?;
        let raws: Vec<&RawValue> = own.object.list::<_, MAX_INTERFACES>("interfaces")?;
        count(&mut self.ports, raws.len(), Counted::Interfaces)?;
        device.interfaces.reserve_exact(raws.len());
        let mut ports = HashMap::new();
        for raw in raws {
            let place = Place::Within(id.as_str(), "interfaces");
            let mut opened = Open::new(Object::nested(raw, place)?);
            let port = self.interface(&mut opened)?;
            let extra = opened.finish(&mut self.room)?;
            if !extra.is_empty() {
                ports.insert(port.id.clone(), extra);
            }
            device.interfaces.push(port);
        }
        if !ports.is_empty() {
            self.kept.ports.insert(id.clone(), ports);
        }
        Ok((id, device))
    }

    fn interface(&mut self, own: &mut Open) -> Result<Interface, FormatError> {
        let id = id(own)?;
        let name: String = own.object.read("name")?.unwrap_or_default();
        Ok(Interface {
            kind: own.word("kind")?.unwrap_or_default(),
            nature: own.word("nature")?.unwrap_or_default(),
            role: own.word("role")?,
            speed: speed(own)?,
            shared: own.object.read("shared")?.unwrap_or_default(),
            disabled: own.object.read("disabled")?.unwrap_or_default(),
            wired_elsewhere: own.object.read("wiredElsewhere")?.unwrap_or_default(),
            address: own.object.read("address")?,
            vlans: self.port_vlans(own, &id)?,
            details: details::port(own)?,
            ..Interface::new(id, name)
        })
    }

    fn port_vlans(&mut self, owner: &mut Open, id: &ObjectId) -> Result<Option<PortVlans>, FormatError> {
        let Some(raw) = owner.object.raw("vlans") else {
            return Ok(None);
        };
        let mut own = Open::new(Object::nested(raw, Place::Within(id.as_str(), "vlans"))?);
        let tagged: Option<String> = own.object.read("tagged")?;
        let tagged = tagged.map(|text| VlanList::parse(&text).ok_or_else(|| own.object.invalid("tagged")));
        let vlans = PortVlans {
            tagged: tagged.transpose()?,
            untagged: vlan_id(&mut own, "untagged")?,
            mode: own.word("mode")?.unwrap_or_default(),
            voice: vlan_id(&mut own, "voice")?,
        };
        let extra = own.finish(&mut self.room)?;
        owner.nest("vlans", extra);
        Ok(Some(vlans))
    }

    fn link(&mut self, own: &mut Open) -> Result<(ObjectId, Link), FormatError> {
        let id = id(own)?;
        let (a, b) = (end(own, "a")?, end(own, "b")?);
        let mut link = Link::new(id.clone(), a, b, own.word("medium")?.unwrap_or(Medium::Copper));
        link.style = own.word("style")?;
        link.shape = own.word("shape")?;
        link.page = page(own)?;
        let home = self.rank(&id, link.page.as_ref())?;
        (link.waypoints, link.landing, link.bend) = self.path(own, &id)?;
        link.speed = speed(own)?;
        link.shows_ports = own.object.read("showsPorts")?;
        link.details = details::link(own, &id, &mut self.room)?;
        let route = own.object.raw("route").and_then(route);
        if let Some(route) = route.filter(|_| has_route(&link.waypoints, link.landing)) {
            self.routes.set(home, id.clone(), route);
        }
        link.elsewhere = self.elsewhere(own, &id, home, Self::trace)?;
        Ok((id, link))
    }

    /// Le tracé posé à la main, sur une page : points de passage, palier et courbure.
    fn path(&mut self, own: &mut Open, id: &ObjectId) -> Result<Path, FormatError> {
        let points = self.waypoints(own)?;
        Ok((points, self.landing(own, id)?, own.object.read("bend")?))
    }

    fn waypoints(&mut self, own: &mut Open) -> Result<Vec<Position>, FormatError> {
        let points: Vec<[f64; 2]> = own.object.list::<_, MAX_WAYPOINTS>("points")?;
        count(&mut self.points, points.len(), Counted::Waypoints)?;
        Ok(points.into_iter().map(|[x, y]| Position { x, y }).collect())
    }

    fn trace(
        &mut self,
        own: &mut Open,
        id: &ObjectId,
        (rank, page): (usize, ObjectId),
    ) -> Result<Option<Trace>, FormatError> {
        let (waypoints, landing, bend) = self.path(own, id)?;
        let route = own.object.raw("route").and_then(route);
        if let Some(route) = route.filter(|_| has_route(&waypoints, landing) && self.recalled < MAX_TRACES) {
            self.recalled += 1;
            self.routes.set(rank, id.clone(), route);
        }
        let trace = Trace {
            page,
            waypoints,
            landing,
            bend,
        };
        if trace.is_empty() {
            return Ok(None);
        }
        count(&mut self.traces, 1, Counted::Traces)?;
        Ok(Some(trace))
    }

    fn landing(&mut self, owner: &mut Open, id: &ObjectId) -> Result<Option<Landing>, FormatError> {
        let Some(raw) = owner.object.raw("landing") else {
            return Ok(None);
        };
        let mut own = Open::new(Object::nested(raw, Place::Within(id.as_str(), "landing"))?);
        let horizontal: Option<f64> = own.object.read("horizontal")?;
        let vertical: Option<f64> = own.object.read("vertical")?;
        let landing = match (horizontal, vertical) {
            (Some(y), None) => Landing::Horizontal(y),
            (None, Some(x)) => Landing::Vertical(x),
            (Some(_), Some(_)) => return Err(owner.object.invalid("landing")),
            // Une autre sorte de palier : comme un mot inconnu.
            (None, None) => {
                own.finish(&mut Room::new(MAX_KEPT))?;
                owner.keep("landing", raw.get());
                return Ok(None);
            }
        };
        let extra = own.finish(&mut self.room)?;
        owner.nest("landing", extra);
        Ok(Some(landing))
    }

    fn aggregate(&mut self, own: &mut Open) -> Result<(ObjectId, Aggregate), FormatError> {
        let id = id(own)?;
        let device: String = own.object.need("device")?;
        let members: Vec<String> = own.object.list::<_, MAX_MEMBERS>("members")?;
        let aggregate = Aggregate {
            id: id.clone(),
            device: ObjectId::new(device),
            name: own.object.read("name")?.unwrap_or_default(),
            members: members.iter().map(ObjectId::new).collect(),
            vlans: self.port_vlans(own, &id)?,
            lacp: own.word("lacp")?,
        };
        Ok((id, aggregate))
    }
}

fn id(own: &mut Open) -> Result<ObjectId, FormatError> {
    // Le nom de l'objet dans un refus reste sa place : son identifiant ne se lit pas.
    let id: String = own.object.need("id")?;
    own.object.name(&id);
    Ok(ObjectId::new(id))
}

fn page(own: &mut Open) -> Result<Option<ObjectId>, FormatError> {
    let page: Option<String> = own.object.read("page")?;
    Ok(page.map(ObjectId::new))
}

fn group(own: &mut Open) -> Result<Option<ObjectId>, FormatError> {
    let group: Option<String> = own.object.read("group")?;
    Ok(group.map(ObjectId::new))
}

fn place(own: &mut Open, key: &'static str) -> Result<Position, FormatError> {
    let [x, y]: [f64; 2] = own.object.need(key)?;
    Ok(Position { x, y })
}

fn extent(own: &mut Open) -> Result<Option<Extent>, FormatError> {
    let size: Option<[f64; 2]> = own.object.read("size")?;
    Ok(size.map(|[width, height]| Extent { width, height }))
}

fn color(own: &mut Open) -> Result<Option<Color>, FormatError> {
    let color: Option<String> = own.object.read("color")?;
    let color = color.map(|text| Color::parse(&text).ok_or_else(|| own.object.invalid("color")));
    color.transpose()
}

fn end(own: &mut Open, key: &'static str) -> Result<End, FormatError> {
    let ends: List<String, 2> = own.object.need(key)?;
    let is_whole = ends.total == ends.items.len();
    let mut ids = ends.items.iter().map(ObjectId::new);
    let device = ids.next().filter(|_| is_whole);
    Ok(End {
        device: device.ok_or_else(|| own.object.invalid(key))?,
        interface: ids.next(),
    })
}

fn speed(own: &mut Open) -> Result<Option<Speed>, FormatError> {
    let mbits: Option<u32> = own.object.read("speed")?;
    let speed = mbits.map(|mbits| Speed::from_mbits(mbits).ok_or_else(|| own.object.invalid("speed")));
    speed.transpose()
}

fn vlan_id(own: &mut Open, key: &'static str) -> Result<Option<VlanId>, FormatError> {
    let number: Option<u16> = own.object.read(key)?;
    let id = number.map(|number| VlanId::new(number).ok_or_else(|| own.object.invalid(key)));
    id.transpose()
}

/// Une route, si elle se lit et reste dans ses bornes. Sinon le câble en choisira une.
fn route(raw: &RawValue) -> Option<Route> {
    let parts: List<&RawValue, 5> = serde_json::from_str(raw.get()).ok()?;
    let shape: String = serde_json::from_str(parts.items.first()?.get()).ok()?;
    let number = |rank: usize| serde_json::from_str::<f64>(parts.items.get(rank)?.get()).ok();
    let route = Route {
        shape: RouteShape::find(&shape)?,
        start: number(1)?,
        end: number(2)?,
        middle: number(3)?,
        landing: match parts.total {
            4 => None,
            5 => Some(number(4)?),
            _ => return None,
        },
    };
    route.is_valid().then_some(route)
}

/// Vrai pour un câble dont la route peut être retenue : l'utilisateur ne l'a pas tracée lui-même.
pub fn has_route(waypoints: &[Position], landing: Option<Landing>) -> bool {
    waypoints.is_empty() && landing.is_none()
}
