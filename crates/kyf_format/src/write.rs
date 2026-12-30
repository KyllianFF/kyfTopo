//! Du document aux octets.

use crate::archive::{self, Entry};
use crate::error::FormatError;
use crate::json::Json;
use crate::kept::{Extra, Kept, write_word};
use crate::read::has_route;
use crate::words::Word;
use crate::{MAX_DOCUMENT, MAX_FILE, MAX_RECOVERY, MIMETYPE, Route, Routes, entry, manifest};
use kyf_model::{
    Aggregate, CableShape, Device, DeviceSize, Document, End, Interface, LabelSettings, Landing, Link,
    Medium, ObjectId, PortKind, PortMode, PortNature, PortVlans, Speed, Vlan,
};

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
    let text = Writer { kept, routes }.document(document);
    if text.len() > MAX_DOCUMENT || recovery.is_some_and(|recovery| recovery.len() > MAX_RECOVERY) {
        return Err(FormatError::NotWritten);
    }
    let mut own = vec![
        Entry::stored(entry::MIMETYPE, MIMETYPE.as_bytes()),
        Entry::deflated(entry::MANIFEST, manifest::write(&kept.manifest).as_bytes())?,
        Entry::deflated(entry::DOCUMENT, text.as_bytes())?,
    ];
    if let Some(recovery) = recovery {
        own.push(Entry::deflated(entry::RECOVERY, recovery)?);
    }
    let bytes = archive::pack(own.iter().chain(&kept.entries))?;
    if bytes.len() > MAX_FILE {
        return Err(FormatError::NotWritten);
    }
    Ok(bytes)
}

/// `None` pour la valeur par défaut, qui ne s'écrit pas.
fn unless<T: PartialEq>(value: T, usual: T) -> Option<T> {
    (value != usual).then_some(value)
}

struct Writer<'a> {
    kept: &'a Kept,
    routes: &'a Routes,
}

impl Writer<'_> {
    fn document(&self, document: &Document) -> String {
        let mut json = Json(String::with_capacity(document.size()));
        let kept = self.kept;
        json.0.push_str("{\n");
        json.text_field("title", document.title());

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
        json.lines("devices", document.devices(), |json, device| {
            self.device(json, device)
        });
        json.lines("links", document.links(), |json, link| self.link(json, link));
        json.lines("aggregates", document.aggregates(), |json, aggregate| {
            self.aggregate(json, aggregate);
        });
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
            if let Some(color) = vlan.color {
                json.text_field("color", &color.to_string());
            }
        });
    }

    fn device(&self, json: &mut Json, device: &Device) {
        self.object(json, &device.id, |json, extra| {
            json.text_field("kind", &device.kind);
            json.text_field("name", &device.name);
            json.key("at");
            json.row([device.position.x, device.position.y], Json::number);
            write_word(json, "size", unless(device.size, DeviceSize::Normal), extra);
            address(json, device.address.as_deref());
            json.flag("locked", device.locked, false);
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
            if !link.waypoints.is_empty() {
                json.key("points");
                json.row(&link.waypoints, |json, point| {
                    json.row([point.x, point.y], Json::number)
                });
            }
            landing(json, link.landing, extra);
            if let Some(bend) = link.bend {
                json.number_field("bend", bend);
            }
            speed(json, link.speed);
            if let Some(shows) = link.shows_ports {
                json.flag("showsPorts", shows, !shows);
            }
            let route = self.routes.get(&link.id).filter(|_| has_route(link));
            if let Some(route) = route.filter(|route| route.is_valid()) {
                write_route(json, route);
            }
        });
    }

    fn aggregate(&self, json: &mut Json, aggregate: &Aggregate) {
        self.object(json, &aggregate.id, |json, extra| {
            json.text_field("device", aggregate.device.as_str());
            json.text_field("name", &aggregate.name);
            json.key("members");
            json.row(&aggregate.members, |json, member| json.text(member.as_str()));
            vlans(json, aggregate.vlans.as_ref(), extra);
        });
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
