//! Du document aux octets.

use crate::archive::{self, Entry};
use crate::details;
use crate::error::FormatError;
use crate::json::Json;
use crate::kept::{Extra, Kept, write_word};
use crate::read::has_route;
use crate::words::Word;
use crate::{MAX_DOCUMENT, MAX_FILE, MAX_RECOVERY, MIMETYPE, Route, Routes, entry, images, manifest};
use kyf_model::{
    Aggregate, Area, AreaKind, AreaShape, CableShape, Color, Device, DeviceSize, Document, End, Extent,
    Interface, LabelSettings, Landing, Link, MAX_TRACES, Medium, Note, NoteKind, ObjectId, Page, PortKind,
    PortMode, PortNature, PortVlans, Position, Presence, Relation, RelationKind, Speed, Status, Trace, View,
    Vlan,
};
use std::cell::Cell;

/// Écrit un fichier. Les mêmes valeurs donnent les mêmes octets, pour une même version de kyfTopo. `kept` et `routes` peuvent
/// parler d'objets qui ne sont plus là. `recovery` : le contenu de `recovery.json`, pour une copie de reprise seulement.
///
/// # Errors
/// [`FormatError::ReadOnly`] si `kept` vient d'un fichier en lecture seule. Rien d'autre ne doit arriver : un document qui existe
/// s'écrit.
pub fn write(
    document: &Document,
    kept: &Kept,
    routes: &Routes,
    recovery: Option<&[u8]>,
) -> Result<Vec<u8>, FormatError> {
    if kept.is_locked {
        return Err(FormatError::ReadOnly);
    }
    let writer = Writer {
        document,
        kept,
        routes,
        recalled: Cell::new(0),
    };
    let text = writer.document();
    if text.len() > MAX_DOCUMENT || recovery.is_some_and(|recovery| recovery.len() > MAX_RECOVERY) {
        return Err(FormatError::NotWritten);
    }
    let mut own = vec![
        Entry::stored(entry::MIMETYPE, MIMETYPE.as_bytes()),
        Entry::deflated(
            entry::MANIFEST,
            manifest::write(document, &kept.manifest).as_bytes(),
        )?,
        Entry::deflated(entry::DOCUMENT, text.as_bytes())?,
    ];
    if let Some(recovery) = recovery {
        own.push(Entry::deflated(entry::RECOVERY, recovery)?);
    }
    let cited = images::cited(document);
    let images = kept.images.iter().filter(|(name, _)| cited.contains(name));
    let images = images.map(|(_, image)| image);
    let bytes = archive::pack(own.iter().chain(&kept.entries).chain(images))?;
    if bytes.len() > MAX_FILE {
        return Err(FormatError::NotWritten);
    }
    Ok(bytes)
}

/// `None` pour la valeur par défaut, qui ne s'écrit pas.
pub fn unless<T: PartialEq>(value: T, usual: T) -> Option<T> {
    (value != usual).then_some(value)
}

struct Writer<'a> {
    document: &'a Document,
    kept: &'a Kept,
    routes: &'a Routes,
    /// Les routes déjà écrites hors de la page de leur câble : [`MAX_TRACES`] au plus, comme à la lecture.
    recalled: Cell<usize>,
}

impl Writer<'_> {
    fn document(&self) -> String {
        let (document, kept) = (self.document, self.kept);
        let mut json = Json(String::with_capacity(document.size()));
        json.0.push_str("{\n");
        json.text_field("title", document.title());
        if !document.description().is_empty() {
            json.text_field("description", document.description());
        }
        write_word(
            &mut json,
            "view",
            unless(document.view(), View::default()),
            Some(&kept.root),
        );

        let cabling = document.cabling();
        json.object("cabling", |json| {
            let shape = unless(cabling.shape, CableShape::default());
            write_word(json, "shape", shape, Some(&kept.cabling));
            json.flag("combed", cabling.combed, false);
            kept.cabling.write(json);
        });
        let (labels, usual) = (document.labels(), LabelSettings::default());
        json.object("labels", |json| {
            json.flag("ports", labels.ports, usual.ports);
            write_word(
                json,
                "vlans",
                unless(labels.vlans, usual.vlans),
                Some(&kept.labels),
            );
            json.flag("addresses", labels.addresses, usual.addresses);
            json.flag("bundleSpeeds", labels.bundle_speeds, usual.bundle_speeds);
            json.flag("compact", labels.compact, usual.compact);
            kept.labels.write(json);
        });
        json.lines("vlans", document.vlans(), |json, vlan| self.vlan(json, vlan));
        json.lines("pages", document.pages(), |json, page| self.page(json, page));
        json.lines("devices", document.devices(), |json, device| {
            self.device(json, device)
        });
        json.lines("links", document.links(), |json, link| self.link(json, link));
        json.lines("aggregates", document.aggregates(), |json, aggregate| {
            self.aggregate(json, aggregate);
        });
        json.lines("areas", document.areas(), |json, area| self.area(json, area));
        json.lines("notes", document.notes(), |json, note| self.note(json, note));
        json.lines("relations", document.relations(), |json, relation| {
            self.relation(json, relation);
        });
        details::write_all_ignored(&mut json, document.ignored(), &kept.root);
        kept.root.write(&mut json);
        json.0.push_str("\n}\n");
        json.0
    }

    /// Un objet qui commence par son identifiant et finit par ses champs inconnus.
    fn object(&self, json: &mut Json, id: &ObjectId, write: impl FnOnce(&mut Json, Option<&Extra>)) {
        let extra = self.kept.objects.get(id);
        json.0.push('{');
        json.text_field("id", id.as_str());
        write(json, extra);
        if let Some(extra) = extra {
            extra.write(json);
        }
        json.0.push('}');
    }

    fn vlan(&self, json: &mut Json, vlan: &Vlan) {
        self.object(json, &vlan.id, |json, _| {
            json.raw("number", &vlan.number.to_string());
            json.text_field("name", &vlan.name);
            write_color(json, vlan.color);
            details::write_vlan(json, vlan.details.as_deref());
        });
    }

    fn area(&self, json: &mut Json, area: &Area) {
        self.object(json, &area.id, |json, extra| {
            self.own_page(json, area.page.as_ref());
            write_word(json, "kind", unless(area.kind, AreaKind::default()), extra);
            write_word(json, "shape", unless(area.shape, AreaShape::default()), extra);
            json.text_field("name", &area.name);
            place(json, "at", area.position);
            extent(json, area.size);
            write_color(json, area.color);
            json.flag("locked", area.locked, false);
            write_group(json, area.group.as_ref());
        });
    }

    fn note(&self, json: &mut Json, note: &Note) {
        self.object(json, &note.id, |json, extra| {
            self.own_page(json, note.page.as_ref());
            write_word(json, "kind", unless(note.kind, NoteKind::default()), extra);
            json.text_field("text", &note.text);
            place(json, "at", note.position);
            if let Some(size) = note.size {
                extent(json, size);
            }
            if let Some(tip) = note.tip {
                place(json, "to", tip);
            }
            if note.angle != 0.0 {
                json.number_field("angle", note.angle);
            }
            write_color(json, note.color);
            match (note.image, extra.and_then(|extra| extra.unknown("image"))) {
                (Some(image), _) => json.text_field("image", &image.to_string()),
                (None, Some(value)) => json.raw("image", value),
                (None, None) => {}
            }
            write_group(json, note.group.as_ref());
        });
    }

    fn relation(&self, json: &mut Json, relation: &Relation) {
        self.object(json, &relation.id, |json, extra| {
            let kind = unless(relation.kind, RelationKind::default());
            write_word(json, "kind", kind, extra);
            json.text_field("a", relation.a.as_str());
            json.text_field("b", relation.b.as_str());
            json.text_field("name", &relation.name);
            self.own_page(json, relation.page.as_ref());
            points(json, &relation.waypoints);
            json.list("elsewhere", |json| self.courses(json, relation));
            write_word(json, "status", unless(relation.status, Status::default()), extra);
        });
    }

    /// Ce qu'une relation a sur d'autres pages que la sienne : ses points, puis, dans l'ordre des pages, ce qui n'est qu'inconnu.
    fn courses(&self, json: &mut Json, relation: &Relation) {
        let mut all: Vec<(&ObjectId, &[Position])> = Vec::new();
        all.extend(relation.elsewhere.iter().map(|own| (&own.page, &*own.waypoints)));
        if self.kept.elsewhere.contains_key(&relation.id) {
            let home = self.document.page_rank(relation.page.as_ref());
            for (rank, page) in self.document.pages().iter().enumerate() {
                let is_said = Some(rank) == home || relation.elsewhere.iter().any(|own| own.page == page.id);
                if !is_said && self.kept.on_page(&relation.id, &page.id).is_some() {
                    all.push((&page.id, &[]));
                }
            }
        }
        for (page, waypoints) in all {
            json.item(|json| {
                json.text_field("page", page.as_str());
                points(json, waypoints);
                if let Some(extra) = self.kept.on_page(&relation.id, page) {
                    extra.write(json);
                }
            });
        }
    }

    /// La page d'un objet. Dès deux pages, elle s'écrit toujours : un autre programme peut alors changer leur ordre sans rien déplacer.
    fn own_page(&self, json: &mut Json, page: Option<&ObjectId>) {
        let pages = self.document.pages();
        let first = pages.first().filter(|_| pages.len() > 1);
        if let Some(page) = page.or(first.map(|page| &page.id)) {
            json.text_field("page", page.as_str());
        }
    }

    fn page(&self, json: &mut Json, page: &Page) {
        self.object(json, &page.id, |json, _| json.text_field("name", &page.name));
    }

    fn device(&self, json: &mut Json, device: &Device) {
        self.object(json, &device.id, |json, extra| {
            json.text_field("kind", &device.kind);
            json.text_field("name", &device.name);
            self.own_page(json, device.page.as_ref());
            place(json, "at", device.position);
            json.list("elsewhere", |json| {
                for Presence { page, position } in &device.elsewhere {
                    json.item(|json| {
                        json.text_field("page", page.as_str());
                        place(json, "at", *position);
                        if let Some(extra) = self.kept.on_page(&device.id, page) {
                            extra.write(json);
                        }
                    });
                }
            });
            write_word(json, "size", unless(device.size, DeviceSize::Normal), extra);
            address(json, device.address.as_deref());
            json.flag("locked", device.locked, false);
            write_group(json, device.group.as_ref());
            details::write_device(json, device.details.as_deref(), extra);
            json.lines("interfaces", &device.interfaces, |json, port| {
                interface(json, port, self.kept.port(&device.id, &port.id));
            });
        });
    }

    fn link(&self, json: &mut Json, link: &Link) {
        self.object(json, &link.id, |json, extra| {
            for (key, end) in [("a", &link.a), ("b", &link.b)] {
                let End { device, interface } = end;
                json.key(key);
                json.row([device].into_iter().chain(interface), |json, id| {
                    json.text(id.as_str())
                });
            }
            write_word(json, "medium", unless(link.medium, Medium::Copper), extra);
            write_word(json, "style", link.style, extra);
            write_word(json, "shape", link.shape, extra);
            self.own_page(json, link.page.as_ref());
            path(json, (&link.waypoints, link.landing, link.bend), extra);
            speed(json, link.speed);
            if let Some(shows) = link.shows_ports {
                json.flag("showsPorts", shows, !shows);
            }
            let home = self.document.page_rank(link.page.as_ref());
            let route = home.and_then(|page| self.routes.get(page, &link.id));
            let route = route.filter(|route| route.is_valid() && has_route(&link.waypoints, link.landing));
            if let Some(route) = route {
                write_route(json, route);
            }
            json.list("elsewhere", |json| self.traces(json, link, home));
            details::write_link(json, link.details.as_deref(), extra);
        });
    }

    /// Ce qu'un câble a sur d'autres pages que la sienne : ses tracés, puis, dans l'ordre des pages, ce qui n'est qu'inconnu ou qu'une
    /// route à retenir.
    fn traces(&self, json: &mut Json, link: &Link, home: Option<usize>) {
        for trace in &link.elsewhere {
            self.trace(json, link, trace, self.document.page_rank(Some(&trace.page)));
        }
        if self.document.pages().len() < 2 {
            return;
        }
        let has_unknown = self.kept.elsewhere.contains_key(&link.id);
        for (rank, page) in self.document.pages().iter().enumerate() {
            if Some(rank) == home || link.elsewhere.iter().any(|trace| trace.page == page.id) {
                continue;
            }
            // Une route ne compte dans la taille du document que là où le câble se dessine.
            let is_routed = self.recalled.get() < MAX_TRACES
                && self.routes.get(rank, &link.id).is_some()
                && self.document.shows(link, rank);
            if has_unknown || is_routed {
                let bare = Trace {
                    page: page.id.clone(),
                    waypoints: Vec::new(),
                    landing: None,
                    bend: None,
                };
                self.trace(json, link, &bare, is_routed.then_some(rank));
            }
        }
    }

    /// `routed` : le rang de la page, si une route peut s'y retenir.
    fn trace(&self, json: &mut Json, link: &Link, trace: &Trace, routed: Option<usize>) {
        let extra = self.kept.on_page(&link.id, &trace.page);
        let route = routed.and_then(|page| self.routes.get(page, &link.id));
        let route = route.filter(|route| {
            let has_room = self.recalled.get() < MAX_TRACES;
            has_room && route.is_valid() && has_route(&trace.waypoints, trace.landing)
        });
        let start = json.0.len();
        let mut is_empty = true;
        json.item(|json| {
            json.text_field("page", trace.page.as_str());
            let bare = json.0.len();
            path(json, (&trace.waypoints, trace.landing, trace.bend), extra);
            if let Some(route) = route {
                self.recalled.set(self.recalled.get() + 1);
                write_route(json, route);
            }
            if let Some(extra) = extra {
                extra.write(json);
            }
            is_empty = json.0.len() == bare;
        });
        // Rien que la page : il n'y a rien à en dire.
        if is_empty {
            json.0.truncate(start);
        }
    }

    fn aggregate(&self, json: &mut Json, aggregate: &Aggregate) {
        self.object(json, &aggregate.id, |json, extra| {
            json.text_field("device", aggregate.device.as_str());
            json.text_field("name", &aggregate.name);
            json.key("members");
            json.row(&aggregate.members, |json, member| json.text(member.as_str()));
            vlans(json, aggregate.vlans.as_ref(), extra);
            write_word(json, "lacp", aggregate.lacp, extra);
        });
    }
}

fn place(json: &mut Json, key: &str, place: Position) {
    json.key(key);
    json.row([place.x, place.y], Json::number);
}

fn extent(json: &mut Json, size: Extent) {
    json.key("size");
    json.row([size.width, size.height], Json::number);
}

fn write_color(json: &mut Json, color: Option<Color>) {
    if let Some(color) = color {
        json.text_field("color", &color.to_string());
    }
}

fn write_group(json: &mut Json, group: Option<&ObjectId>) {
    if let Some(group) = group {
        json.text_field("group", group.as_str());
    }
}

fn points(json: &mut Json, waypoints: &[Position]) {
    if !waypoints.is_empty() {
        json.key("points");
        json.row(waypoints, |json, point| {
            json.row([point.x, point.y], Json::number)
        });
    }
}

/// Le tracé posé à la main, sur une page.
fn path(
    json: &mut Json,
    (waypoints, place, bend): (&[Position], Option<Landing>, Option<f64>),
    extra: Option<&Extra>,
) {
    points(json, waypoints);
    landing(json, place, extra);
    if let Some(bend) = bend {
        json.number_field("bend", bend);
    }
}

fn interface(json: &mut Json, port: &Interface, extra: Option<&Extra>) {
    json.0.push('{');
    json.text_field("id", port.id.as_str());
    json.text_field("name", &port.name);
    write_word(json, "kind", unless(port.kind, PortKind::default()), extra);
    write_word(json, "nature", unless(port.nature, PortNature::default()), extra);
    write_word(json, "role", port.role, extra);
    speed(json, port.speed);
    json.flag("shared", port.shared, false);
    json.flag("disabled", port.disabled, false);
    json.flag("wiredElsewhere", port.wired_elsewhere, false);
    address(json, port.address.as_deref());
    vlans(json, port.vlans.as_ref(), extra);
    details::write_port(json, port.details.as_deref());
    if let Some(extra) = extra {
        extra.write(json);
    }
    json.0.push('}');
}

fn vlans(json: &mut Json, vlans: Option<&PortVlans>, extra: Option<&Extra>) {
    let Some(vlans) = vlans else { return };
    let extra = extra.and_then(|extra| extra.nested("vlans"));
    json.key("vlans");
    json.0.push('{');
    write_word(json, "mode", unless(vlans.mode, PortMode::default()), extra);
    if let Some(untagged) = vlans.untagged {
        json.raw("untagged", &untagged.to_string());
    }
    if let Some(tagged) = &vlans.tagged {
        json.text_field("tagged", &tagged.to_string());
    }
    if let Some(voice) = vlans.voice {
        json.raw("voice", &voice.to_string());
    }
    if let Some(extra) = extra {
        extra.write(json);
    }
    json.0.push('}');
}

fn landing(json: &mut Json, landing: Option<Landing>, extra: Option<&Extra>) {
    let (key, place) = match landing {
        Some(Landing::Horizontal(y)) => ("horizontal", y),
        Some(Landing::Vertical(x)) => ("vertical", x),
        None => {
            if let Some(value) = extra.and_then(|extra| extra.unknown("landing")) {
                json.raw("landing", value);
            }
            return;
        }
    };
    json.key("landing");
    json.0.push('{');
    json.number_field(key, place);
    if let Some(extra) = extra.and_then(|extra| extra.nested("landing")) {
        extra.write(json);
    }
    json.0.push('}');
}

fn write_route(json: &mut Json, route: &Route) {
    json.key("route");
    json.0.push('[');
    json.text(route.shape.text());
    for value in [route.start, route.end, route.middle]
        .into_iter()
        .chain(route.landing)
    {
        json.0.push(',');
        json.number(value);
    }
    json.0.push(']');
}

fn address(json: &mut Json, address: Option<&str>) {
    if let Some(address) = address {
        json.text_field("address", address);
    }
}

fn speed(json: &mut Json, speed: Option<Speed>) {
    if let Some(speed) = speed {
        json.raw("speed", &speed.mbits().to_string());
    }
}
