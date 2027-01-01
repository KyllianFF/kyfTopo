//! Ce que l'on note des objets : le lire, et l'écrire. Un champ vide ne s'écrit pas, et ne se garde pas non plus.

use crate::error::FormatError;
use crate::json::{Json, List, Object, Place};
use crate::kept::{Extra, Opened, Room, write_word};
use crate::write::unless;
use kyf_model::{
    Cited, Detail, DetailMut, DeviceDetails, Ignored, LinkDetails, MAX_CITED, MAX_IGNORED,
    MAX_PORT_ADDRESSES, MAX_PROPERTIES, MAX_STACK, MAX_SUBNETS, MAX_TAGS, Member, ObjectId, PortDetails,
    Property, Status, VlanDetails, noted,
};
use serde_json::value::RawValue;
use std::sync::Arc;

/// Les champs dont le nom et la borne sont au modèle. C'est lui qui refuse un texte trop long.
fn read_texts<const COUNT: usize>(
    own: &mut Opened,
    texts: [DetailMut<'_>; COUNT],
) -> Result<(), FormatError> {
    for (key, _, text) in texts {
        *text = own.object.read(key)?.unwrap_or_default();
    }
    Ok(())
}

fn write_texts<const COUNT: usize>(json: &mut Json, texts: [Detail<'_>; COUNT]) {
    for (key, _, text) in texts {
        if !text.is_empty() {
            json.text_field(key, text);
        }
    }
}

fn write_strings(json: &mut Json, key: &str, all: &[String]) {
    if !all.is_empty() {
        json.key(key);
        json.row(all, |json, text| json.text(text));
    }
}

/// Des objets sans identifiant. Ce que l'un d'eux a d'inconnu se retrouve par ce qu'il dit : voir [`Extra::of_item`].
fn read_items<T, const MAX: usize>(
    own: &mut Opened,
    key: &'static str,
    owner: &str,
    room: &mut Room,
    (read, write): (
        impl Fn(&mut Opened) -> Result<T, FormatError>,
        impl Fn(&mut Json, &T),
    ),
) -> Result<Vec<T>, FormatError> {
    let raws: Vec<&RawValue> = own.object.list::<_, MAX>(key)?;
    let mut all = Vec::with_capacity(raws.len());
    for raw in raws {
        let mut opened = Opened::new(Object::nested(raw, Place::Within(owner, key))?);
        let item = read(&mut opened)?;
        let extra = opened.finish(room)?;
        if !extra.is_empty() {
            let mut json = Json("{".to_owned());
            write(&mut json, &item);
            own.keep_item(key, json.0, extra);
        }
        all.push(item);
    }
    Ok(all)
}

/// Écrit un de ces objets, et ce qu'il avait d'inconnu. `used` : ceux de la même liste qui ont déjà repris le leur.
fn write_item<T>(
    json: &mut Json,
    key: &str,
    item: &T,
    (extra, used): (Option<&Extra>, &mut Vec<usize>),
    write: impl Fn(&mut Json, &T),
) {
    let start = json.0.len();
    json.0.push('{');
    write(json, item);
    let known = json.0.get(start..).unwrap_or_default();
    if let Some(own) = extra.and_then(|extra| extra.of_item(key, known, used)) {
        own.write(json);
    }
    json.0.push('}');
}

fn write_items<T>(
    json: &mut Json,
    key: &str,
    all: &[T],
    extra: Option<&Extra>,
    write: impl Fn(&mut Json, &T),
) {
    if all.is_empty() {
        return;
    }
    let mut used = Vec::new();
    json.key(key);
    json.row(all, |json, item| {
        write_item(json, key, item, (extra, &mut used), &write);
    });
}

fn read_member(own: &mut Opened) -> Result<Member, FormatError> {
    let mut member = Member::default();
    read_texts(own, member.texts_mut())?;
    Ok(member)
}

fn write_member(json: &mut Json, member: &Member) {
    write_texts(json, member.texts());
}

fn read_property(own: &mut Opened) -> Result<Property, FormatError> {
    let mut property = Property::default();
    read_texts(own, property.texts_mut())?;
    if property.name.is_empty() {
        return Err(own.object.invalid("name"));
    }
    Ok(property)
}

fn write_property(json: &mut Json, property: &Property) {
    write_texts(json, property.texts());
}

fn read_ignored(own: &mut Opened) -> Result<Ignored, FormatError> {
    let rule: String = own.object.need("rule")?;
    let cited: Vec<List<String, 2>> = own.object.list::<_, MAX_CITED>("objects")?;
    let objects = cited.into_iter().map(|ids| {
        let is_whole = ids.total == ids.items.len();
        let mut ids = ids.items.into_iter().map(ObjectId::new);
        let object = ids.next().filter(|_| is_whole)?;
        let port = ids.next();
        Some(Cited { object, port })
    });
    let objects: Option<Vec<Cited>> = objects.collect();
    let objects = objects.ok_or_else(|| own.object.invalid("objects"))?;
    Ok(Ignored { rule, objects })
}

fn write_ignored(json: &mut Json, ignored: &Ignored) {
    json.text_field("rule", &ignored.rule);
    if !ignored.objects.is_empty() {
        json.key("objects");
        json.row(&ignored.objects, |json, Cited { object, port }| {
            json.row([object].into_iter().chain(port), |json, id| {
                json.text(id.as_str());
            });
        });
    }
}

/// Les points de la revue à ne plus montrer, du schéma lui-même.
pub fn ignored(root: &mut Opened, room: &mut Room) -> Result<Vec<Ignored>, FormatError> {
    read_items::<_, MAX_IGNORED>(
        root,
        "reviewIgnored",
        "document",
        room,
        (read_ignored, write_ignored),
    )
}

/// Un par ligne.
pub fn write_all_ignored(json: &mut Json, all: &[Ignored], root: &Extra) {
    let mut used = Vec::new();
    json.lines("reviewIgnored", all, |json, item| {
        write_item(
            json,
            "reviewIgnored",
            item,
            (Some(root), &mut used),
            write_ignored,
        );
    });
}

/// Ouvre `details`, et range ce qu'il a d'inconnu.
fn details<T: Default + PartialEq>(
    owner: &mut Opened,
    id: &ObjectId,
    room: &mut Room,
    read: impl FnOnce(&mut Opened, &mut Room) -> Result<T, FormatError>,
) -> Result<Option<Arc<T>>, FormatError> {
    let Some(raw) = owner.object.raw("details") else {
        return Ok(None);
    };
    let mut own = Opened::new(Object::nested(raw, Place::Within(id.as_str(), "details"))?);
    let details = read(&mut own, room)?;
    let extra = own.finish(room)?;
    if !extra.is_empty() {
        // Il peut s'écrire seul, sans rien que le document compte.
        room.take_empty("details");
    }
    owner.nest("details", extra);
    Ok(noted(details))
}

pub fn device(
    owner: &mut Opened,
    id: &ObjectId,
    room: &mut Room,
) -> Result<Option<Arc<DeviceDetails>>, FormatError> {
    details(owner, id, room, |own, room| {
        let mut details = DeviceDetails::default();
        read_texts(own, details.texts_mut())?;
        details.status = own.word("status")?.unwrap_or_default();
        details.criticality = own.word("criticality")?;
        details.tags = own.object.list::<_, MAX_TAGS>("tags")?;
        let id = id.as_str();
        let member = (read_member, write_member);
        details.members = read_items::<_, MAX_STACK>(own, "members", id, room, member)?;
        let property = (read_property, write_property);
        details.properties = read_items::<_, MAX_PROPERTIES>(own, "properties", id, room, property)?;
        Ok(details)
    })
}

pub fn write_device(json: &mut Json, details: Option<&DeviceDetails>, extra: Option<&Extra>) {
    let extra = extra.and_then(|extra| extra.nested("details"));
    let nothing = DeviceDetails::default();
    let own = details.unwrap_or(&nothing);
    json.object("details", |json| {
        write_texts(json, own.texts());
        write_word(json, "status", unless(own.status, Status::default()), extra);
        write_word(json, "criticality", own.criticality, extra);
        write_strings(json, "tags", &own.tags);
        write_items(json, "members", &own.members, extra, write_member);
        write_items(json, "properties", &own.properties, extra, write_property);
        if let Some(extra) = extra {
            extra.write(json);
        }
    });
}

pub fn link(
    owner: &mut Opened,
    id: &ObjectId,
    room: &mut Room,
) -> Result<Option<Arc<LinkDetails>>, FormatError> {
    details(owner, id, room, |own, _| {
        let mut details = LinkDetails::default();
        read_texts(own, details.texts_mut())?;
        details.status = own.word("status")?.unwrap_or_default();
        details.length = own.object.read("lengthM")?;
        Ok(details)
    })
}

pub fn write_link(json: &mut Json, details: Option<&LinkDetails>, extra: Option<&Extra>) {
    let extra = extra.and_then(|extra| extra.nested("details"));
    let nothing = LinkDetails::default();
    let own = details.unwrap_or(&nothing);
    json.object("details", |json| {
        write_texts(json, own.texts());
        write_word(json, "status", unless(own.status, Status::default()), extra);
        if let Some(length) = own.length {
            json.number_field("lengthM", length);
        }
        if let Some(extra) = extra {
            extra.write(json);
        }
    });
}

/// Ceux d'une interface sont dans l'interface elle-même.
pub fn port(own: &mut Opened) -> Result<Option<Arc<PortDetails>>, FormatError> {
    let mut details = PortDetails::default();
    read_texts(own, details.texts_mut())?;
    details.macs = own.object.list::<_, MAX_PORT_ADDRESSES>("macs")?;
    details.more_addresses = own.object.list::<_, MAX_PORT_ADDRESSES>("moreAddresses")?;
    let parent: Option<String> = own.object.read("parent")?;
    details.parent = parent.map(ObjectId::new);
    Ok(noted(details))
}

pub fn write_port(json: &mut Json, details: Option<&PortDetails>) {
    let Some(own) = details else { return };
    write_texts(json, own.texts());
    write_strings(json, "macs", &own.macs);
    write_strings(json, "moreAddresses", &own.more_addresses);
    if let Some(parent) = &own.parent {
        json.text_field("parent", parent.as_str());
    }
}

/// Ceux d'un VLAN sont dans le VLAN lui-même.
pub fn vlan(own: &mut Opened) -> Result<Option<Arc<VlanDetails>>, FormatError> {
    let mut details = VlanDetails::default();
    read_texts(own, details.texts_mut())?;
    details.subnets = own.object.list::<_, MAX_SUBNETS>("subnets")?;
    Ok(noted(details))
}

pub fn write_vlan(json: &mut Json, details: Option<&VlanDetails>) {
    let Some(own) = details else { return };
    write_texts(json, own.texts());
    write_strings(json, "subnets", &own.subnets);
}
