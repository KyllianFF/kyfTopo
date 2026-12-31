//! La place que prend un document une fois écrit, calculée sans l'écrire.
//!
//! C'est une borne : `kyf_format` n'écrit jamais plus. Les textes comptent pour leur vraie longueur, un nombre à virgule pour
//! la plus longue qu'il puisse avoir. Un essai de `kyf_format` compare les deux : un champ ajouté là-bas s'ajoute ici.

use crate::{Aggregate, Device, Interface, Link, ObjectId, PortKind, PortNature, PortVlans, Vlan, VlanList};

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
    vlans.map_or(0, |vlans| VLANS + vlans.tagged.as_ref().map_or(0, list))
}

fn address(address: Option<&String>) -> usize {
    address.map_or(0, |address| r#","address":"#.len() + text(address))
}

fn interface(port: &Interface) -> usize {
    let when = |is_written: bool, field: &str| if is_written { field.len() } else { 0 };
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
        + address(device.address.as_ref())
        + device.interfaces.iter().map(interface).sum::<usize>()
}

pub fn link(link: &Link) -> usize {
    const LINK: usize = concat!(
        r#"{"id":,"a":[,],"b":[,],"medium":"highAvailability","style":"dashed","#,
        r#""shape":"straight","showsPorts":false},"#
    )
    .len();
    const POINTS: usize = r#","points":[]"#.len();
    const LANDING: usize = r#","landing":{"horizontal":}"#.len() + NUMBER;
    const BEND: usize = r#","bend":"#.len() + NUMBER;
    const ROUTE: usize = r#","route":["horizontalZ",,,,]"#.len() + 4 * NUMBER;
    let end = |end: &crate::End| id(&end.device) + end.interface.as_ref().map_or(0, id);
    let trace = if !link.waypoints.is_empty() {
        POINTS + link.waypoints.len() * ("[,],".len() + 2 * NUMBER)
    } else if link.landing.is_none() {
        // La route que le plan lui a trouvée : un câble réglé à la main n'en a pas.
        ROUTE
    } else {
        0
    };
    LINK + 1
        + id(&link.id)
        + end(&link.a)
        + end(&link.b)
        + trace
        + link.landing.map_or(0, |_| LANDING)
        + link.bend.map_or(0, |_| BEND)
        + link.speed.map_or(0, |_| SPEED)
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
}

pub fn vlan(vlan: &Vlan) -> usize {
    r##"{"id":,"number":4094,"name":,"color":"#ffffff"},"##.len() + 1 + id(&vlan.id) + text(&vlan.name)
}
