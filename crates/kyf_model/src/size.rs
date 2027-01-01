//! La place que prend un document une fois écrit, calculée sans l'écrire.
//!
//! C'est une borne : `kyf_format` n'écrit jamais plus. Les textes comptent pour leur vraie longueur, un nombre à virgule pour
//! la plus longue qu'il puisse avoir. Un essai de `kyf_format` compare les deux : un champ ajouté là-bas s'ajoute ici.

use crate::{
    Aggregate, Area, AreaKind, AreaShape, Color, Detail, Device, DeviceDetails, Extent, Ignored, ImageName,
    Interface, Landing, Link, LinkDetails, Note, NoteKind, ObjectId, Page, PortDetails, PortKind, PortNature,
    PortVlans, Position, Relation, RelationKind, Status, View, Vlan, VlanDetails, VlanList,
};

/// Un nombre à virgule, son signe et son exposant compris : `-1.2345678901234567e-300`.
const NUMBER: usize = 24;
/// Un débit, en Mbit/s.
const SPEED: usize = r#","speed":10000000"#.len();

/// Ce qui entoure les listes, avec le réglage des câbles et des étiquettes.
pub const FRAME: usize = concat!(
    r#"{"title":,"cabling":{"shape":"straight","combed":false},"#,
    r#""labels":{"ports":false,"vlans":"hidden","addresses":false,"bundleSpeeds":false,"compact":false},"#,
    r#""vlans":[],"devices":[],"links":[],"aggregates":[]}"#
)
.len()
    // Les fins de ligne, dedans et autour des listes.
    + 32;

/// Un texte entre guillemets. Un guillemet et une barre se doublent, un caractère de contrôle s'écrit `\u001f`.
pub fn text(text: &str) -> usize {
    let extra = |byte: u8| usize::from(byte == b'"' || byte == b'\\') + 5 * usize::from(byte < b' ');
    text.len() + 2 + text.bytes().map(extra).sum::<usize>()
}

fn id(id: &ObjectId) -> usize {
    text(id.as_str())
}

/// Ce que prend `10,20-30`.
fn list(list: &VlanList) -> usize {
    let digits =
        |number: u16| 1 + usize::from(number > 9) + usize::from(number > 99) + usize::from(number > 999);
    // Une virgule ou un tiret suit chaque numéro.
    let range = |(first, last)| digits(first) + 1 + if last == first { 0 } else { digits(last) + 1 };
    list.ranges().map(range).sum()
}

fn vlans(vlans: Option<&PortVlans>) -> usize {
    const VLANS: usize = r#","vlans":{"mode":"hybrid","untagged":4094,"tagged":""}"#.len();
    vlans.map_or(0, |vlans| {
        VLANS + when(vlans.voice.is_some(), r#","voice":4094"#) + vlans.tagged.as_ref().map_or(0, list)
    })
}

/// Les textes notés sur un objet. Un texte vide ne s'écrit pas.
fn texts<const COUNT: usize>(all: [Detail<'_>; COUNT]) -> usize {
    let one = |(key, _, own): Detail<'_>| r#","":"#.len() + key.len() + text(own);
    all.into_iter()
        .filter(|(_, _, own)| !own.is_empty())
        .map(one)
        .sum()
}

/// Une liste de textes, ou d'objets. Vide, elle ne s'écrit pas.
fn listed<T>(key: &str, all: &[T], one: impl Fn(&T) -> usize) -> usize {
    if all.is_empty() {
        return 0;
    }
    r#","":[]"#.len() + key.len() + all.iter().map(|own| one(own) + 1).sum::<usize>()
}

fn strings(key: &str, all: &[String]) -> usize {
    listed(key, all, |own| text(own))
}

const DETAILS: usize = r#","details":{}"#.len();
const STATUS: &str = r#","status":"maintenance""#;

fn device_details(own: &DeviceDetails) -> usize {
    DETAILS
        + texts(own.texts())
        + when(own.status != Status::default(), STATUS)
        + when(own.criticality.is_some(), r#","criticality":"important""#)
        + strings("tags", &own.tags)
        + listed("members", &own.members, |one| "{}".len() + texts(one.texts()))
        + listed("properties", &own.properties, |one| {
            "{}".len() + texts(one.texts())
        })
}

fn port_details(own: &PortDetails) -> usize {
    texts(own.texts())
        + strings("macs", &own.macs)
        + strings("moreAddresses", &own.more_addresses)
        + own
            .parent
            .as_ref()
            .map_or(0, |parent| r#","parent":"#.len() + id(parent))
}

fn link_details(own: &LinkDetails) -> usize {
    DETAILS
        + texts(own.texts())
        + when(own.status != Status::default(), STATUS)
        + own.length.map_or(0, |_| r#","lengthM":"#.len() + NUMBER)
}

fn vlan_details(own: &VlanDetails) -> usize {
    texts(own.texts()) + strings("subnets", &own.subnets)
}

/// Ce que le schéma dit de lui-même. Vide, ce ne s'écrit pas.
pub fn description(own: &str) -> usize {
    if own.is_empty() {
        return 0;
    }
    r#","description":"#.len() + text(own)
}

pub fn view(view: View) -> usize {
    when(view != View::default(), r#","view":"virtualization""#)
}

/// Un point de la revue à ne plus montrer.
pub fn ignored(own: &Ignored) -> usize {
    r#"{"rule":},"#.len()
        + 1
        + text(&own.rule)
        + listed("objects", &own.objects, |cited| {
            "[,]".len() + id(&cited.object) + cited.port.as_ref().map_or(0, id)
        })
}

fn address(address: Option<&String>) -> usize {
    address.map_or(0, |address| r#","address":"#.len() + text(address))
}

fn interface(port: &Interface) -> usize {
    r#"{"id":,"name":},"#.len()
        + 1
        + id(&port.id)
        + text(&port.name)
        + when(port.kind != PortKind::default(), r#","kind":"console""#)
        + when(
            port.nature != PortNature::default(),
            r#","nature":"subInterface""#,
        )
        + when(port.role.is_some(), r#","role":"management""#)
        + when(port.shared, r#","shared":true"#)
        + when(port.disabled, r#","disabled":true"#)
        + when(port.wired_elsewhere, r#","wiredElsewhere":true"#)
        + port.speed.map_or(0, |_| SPEED)
        + address(port.address.as_ref())
        + vlans(port.vlans.as_ref())
        + port.details.as_deref().map_or(0, port_details)
}

/// Ce que prend un champ, s'il s'écrit.
fn when(is_written: bool, field: &str) -> usize {
    if is_written { field.len() } else { 0 }
}

/// Une liste d'objets que les anciens fichiers n'ont pas. Vide, elle ne s'écrit pas.
pub fn lines<T>(key: &str, objects: &[T], one: impl Fn(&T) -> usize) -> usize {
    if objects.is_empty() {
        return 0;
    }
    r#","":[]"#.len() + 2 + key.len() + objects.iter().map(one).sum::<usize>()
}

/// Le groupe d'un objet, s'il en a un.
fn group(group: Option<&ObjectId>) -> usize {
    group.map_or(0, |group| r#","group":"#.len() + id(group))
}

fn color(color: Option<Color>) -> usize {
    when(color.is_some(), r##","color":"#ffffff""##)
}

/// Un champ dont la valeur est deux nombres.
fn pair(key: &str) -> usize {
    r#","":[,]"#.len() + key.len() + 2 * NUMBER
}

fn extent(extent: Option<Extent>) -> usize {
    extent.map_or(0, |_| pair("size"))
}

pub fn area(area: &Area) -> usize {
    r#"{"id":},"#.len()
        + 1
        + id(&area.id)
        + own_page(area.page.as_ref())
        + when(area.kind != AreaKind::default(), r#","kind":"building""#)
        + when(area.shape != AreaShape::default(), r#","shape":"rounded""#)
        + r#","name":"#.len()
        + text(&area.name)
        + pair("at")
        + extent(Some(area.size))
        + color(area.color)
        + when(area.locked, r#","locked":true"#)
        + group(area.group.as_ref())
}

pub fn note(note: &Note) -> usize {
    let image = |_: ImageName| r#","image":"images/.png""#.len() + 64;
    r#"{"id":},"#.len()
        + 1
        + id(&note.id)
        + own_page(note.page.as_ref())
        + when(note.kind != NoteKind::default(), r#","kind":"rectangle""#)
        + r#","text":"#.len()
        + text(&note.text)
        + pair("at")
        + extent(note.size)
        + note.tip.map_or(0, |_| pair("to"))
        + when(note.angle != 0.0, r#","angle":"#)
        + if note.angle == 0.0 { 0 } else { NUMBER }
        + color(note.color)
        + note.image.map_or(0, image)
        + group(note.group.as_ref())
}

pub fn relation(relation: &Relation) -> usize {
    let points = |waypoints: &[Position]| match waypoints.len() {
        0 => 0,
        count => r#","points":[]"#.len() + count * ("[,],".len() + 2 * NUMBER),
    };
    r#"{"id":,"a":,"b":,"name":},"#.len()
        + 1
        + id(&relation.id)
        + id(&relation.a)
        + id(&relation.b)
        + when(
            relation.kind != RelationKind::default(),
            r#","kind":"highAvailability""#,
        )
        + text(&relation.name)
        + own_page(relation.page.as_ref())
        + points(&relation.waypoints)
        + elsewhere(&relation.elsewhere, |own| {
            r#"{"page":},"#.len() + id(&own.page) + points(&own.waypoints)
        })
        + when(relation.status != Status::default(), STATUS)
}

/// La page d'un objet, s'il la dit.
pub fn own_page(page: Option<&ObjectId>) -> usize {
    page.map_or(0, |page| r#","page":"#.len() + id(page))
}

/// La liste des pages. Vide, elle ne s'écrit pas.
pub fn pages(pages: &[Page]) -> usize {
    const PAGES: usize = r#","pages":[]"#.len() + 2;
    if pages.is_empty() {
        return 0;
    }
    let page = |page: &Page| r#"{"id":,"name":},"#.len() + 1 + id(&page.id) + text(&page.name);
    PAGES + pages.iter().map(page).sum::<usize>()
}

/// Ce qui entoure ce qu'un objet a sur d'autres pages.
const ELSEWHERE: usize = r#","elsewhere":[]"#.len();

fn elsewhere<T>(others: &[T], one: impl Fn(&T) -> usize) -> usize {
    if others.is_empty() {
        return 0;
    }
    ELSEWHERE + others.iter().map(one).sum::<usize>()
}

pub fn device(device: &Device) -> usize {
    const DEVICE: usize =
        r#"{"id":,"kind":,"name":,"at":[,],"size":"normal","locked":true,"interfaces":[]},"#.len();
    DEVICE
        + 2
        + 2 * NUMBER
        + id(&device.id)
        + text(&device.kind)
        + text(&device.name)
        + own_page(device.page.as_ref())
        + elsewhere(&device.elsewhere, |place| {
            r#"{"page":,"at":[,]},"#.len() + 2 * NUMBER + id(&place.page)
        })
        + address(device.address.as_ref())
        + group(device.group.as_ref())
        + device.details.as_deref().map_or(0, device_details)
        + device.interfaces.iter().map(interface).sum::<usize>()
}

pub fn link(link: &Link) -> usize {
    const LINK: usize = concat!(
        r#"{"id":,"a":[,],"b":[,],"medium":"highAvailability","style":"dashed","#,
        r#""shape":"straight","showsPorts":false},"#
    )
    .len();
    let end = |end: &crate::End| id(&end.device) + end.interface.as_ref().map_or(0, id);
    LINK + 1
        + id(&link.id)
        + end(&link.a)
        + end(&link.b)
        + own_page(link.page.as_ref())
        + trace(&link.waypoints, link.landing, link.bend)
        + elsewhere(&link.elsewhere, |own| {
            r#"{"page":},"#.len() + id(&own.page) + trace(&own.waypoints, own.landing, own.bend)
        })
        + link.speed.map_or(0, |_| SPEED)
        + link.details.as_deref().map_or(0, link_details)
}

const ROUTE: usize = r#","route":["horizontalZ",,,,]"#.len() + 4 * NUMBER;

/// Le tracé d'un câble sur une page.
fn trace(waypoints: &[Position], landing: Option<Landing>, bend: Option<f64>) -> usize {
    const POINTS: usize = r#","points":[]"#.len();
    const LANDING: usize = r#","landing":{"horizontal":}"#.len() + NUMBER;
    const BEND: usize = r#","bend":"#.len() + NUMBER;
    let path = if !waypoints.is_empty() {
        POINTS + waypoints.len() * ("[,],".len() + 2 * NUMBER)
    } else if landing.is_none() {
        // La route que le plan lui a trouvée : un câble réglé à la main n'en a pas.
        ROUTE
    } else {
        0
    };
    path + landing.map_or(0, |_| LANDING) + bend.map_or(0, |_| BEND)
}

/// Une route retenue sur une page où son câble n'a pas de tracé à lui. `page` : ce que prend l'identifiant de celle-ci.
pub fn recalled(page: usize) -> usize {
    ELSEWHERE + r#"{"page":},"#.len() + page + ROUTE
}

pub fn aggregate(aggregate: &Aggregate) -> usize {
    r#"{"id":,"device":,"name":,"members":[]},"#.len()
        + 1
        + id(&aggregate.id)
        + id(&aggregate.device)
        + text(&aggregate.name)
        + aggregate
            .members
            .iter()
            .map(|member| id(member) + 1)
            .sum::<usize>()
        + vlans(aggregate.vlans.as_ref())
        + when(aggregate.lacp.is_some(), r#","lacp":"passive""#)
}

pub fn vlan(vlan: &Vlan) -> usize {
    r##"{"id":,"number":4094,"name":,"color":"#ffffff"},"##.len()
        + 1
        + id(&vlan.id)
        + text(&vlan.name)
        + vlan.details.as_deref().map_or(0, vlan_details)
}
