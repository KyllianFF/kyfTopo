//! Les types d'équipement et leurs dessins.
//!
//! Tout vient de `catalog/` : ajouter un type, c'est ajouter une ligne et un SVG, sans toucher au code. Les clés
//! sont celles de kyfRev, puisqu'elles sont dans ses fichiers.

use kyf_model::{Interface, ObjectId, PortKind, PortNature, PortRole, Speed, fold};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Le type dont le dessin remplace celui d'un type inconnu.
pub const GENERIC: &str = "generique";

/// Un type d'équipement.
#[derive(Debug)]
pub struct DeviceKind {
    /// Clé stable, écrite dans les fichiers.
    pub key: &'static str,
    /// Nom affiché.
    pub name: &'static str,
    /// Nom court, sous une tuile : « Cœur ».
    pub short: &'static str,
    /// Début du nom d'un nouvel équipement : « SW » donne « SW 1 ».
    pub prefix: &'static str,
    /// Autres noms sous lesquels il se cherche.
    aliases: &'static str,
    /// Clé de la famille : `reseau`, `serveurs`, `stockage`, `terminaux`, `infrastructure` ou `contexte`.
    pub category: &'static str,
    /// Son rang parmi les plus courants, à montrer d'abord.
    common: Option<u8>,
    /// Le dessin, un SVG entier dans un carré de 64 sur 64.
    pub svg: &'static str,
    /// La couleur qui résume le dessin quand il est trop petit pour se lire.
    pub color: [u8; 3],
    /// Ce que le dessin occupe vraiment dans son carré : gauche, haut, droite, bas. Les câbles s'arrêtent là.
    pub extent: [u8; 4],
    /// Son nom s'écrit d'abord dessous, même si sa famille l'écrit à côté.
    pub name_below: bool,
    /// Vrai si ses interfaces acceptent plusieurs câbles.
    shared: bool,
    /// Les interfaces d'un équipement neuf.
    ports: &'static [Ports],
}

/// Des ports qui se suivent, du même genre.
#[derive(Debug)]
struct Ports {
    /// `{p}` y devient le numéro.
    name: &'static str,
    count: u16,
    first: u16,
    kind: PortKind,
    /// En Mbit/s.
    speed: Option<u32>,
    role: Option<PortRole>,
}

impl DeviceKind {
    /// Combien d'interfaces a un équipement neuf.
    pub fn port_count(&self) -> usize {
        self.ports.iter().map(|ports| usize::from(ports.count)).sum()
    }

    /// Les interfaces d'un équipement neuf, dans l'ordre. `id` donne à chacune son identifiant.
    pub fn interfaces(&self, mut id: impl FnMut() -> ObjectId) -> Vec<Interface> {
        let mut all = Vec::new();
        for ports in self.ports {
            all.extend((0..ports.count).map(|rank| Interface {
                kind: ports.kind,
                shared: self.shared,
                nature: match ports.kind {
                    PortKind::Virtual => PortNature::Virtual,
                    _ => PortNature::Physical,
                },
                role: ports.role,
                speed: ports.speed.and_then(Speed::from_mbits),
                ..Interface::new(id(), ports.name.replace("{p}", &(ports.first + rank).to_string()))
            }));
        }
        all
    }
}

include!(concat!(env!("OUT_DIR"), "/devices.rs"));

static INDEX: LazyLock<HashMap<&'static str, &'static DeviceKind>> =
    LazyLock::new(|| DEVICES.iter().map(|device| (device.key, device)).collect());

/// Tous les types, les plus courants d'abord, avec le texte où ils se cherchent.
static SEARCHED: LazyLock<Vec<(&'static DeviceKind, String)>> = LazyLock::new(|| {
    let mut all: Vec<&DeviceKind> = DEVICES.iter().collect();
    all.sort_by_key(|device| device.common.unwrap_or(u8::MAX));
    let text = |device: &DeviceKind| {
        let names = [
            device.name,
            device.short,
            device.prefix,
            device.key,
            device.aliases,
        ];
        fold(&names.join(" "))
    };
    all.into_iter().map(|device| (device, text(device))).collect()
});

/// Les types qui ont tous ces mots, sans casse ni accents : les plus courants d'abord, puis l'ordre du catalogue. Sans aucun mot,
/// tous.
pub fn search(text: &str) -> impl Iterator<Item = &'static DeviceKind> {
    let text = fold(text);
    let has = move |names: &str| text.split_whitespace().all(|word| names.contains(word));
    let found = SEARCHED.iter().filter(move |(_, names)| has(names));
    found.map(|(device, _)| *device)
}

/// Tous les types, dans l'ordre du catalogue.
pub fn all() -> &'static [DeviceKind] {
    DEVICES
}

/// Un type par sa clé, ou `None` s'il est inconnu.
pub fn find(kind: &str) -> Option<&'static DeviceKind> {
    INDEX.get(kind).copied()
}

/// Un type par sa clé ; le type générique s'il est inconnu.
pub fn find_or_generic(kind: &str) -> &'static DeviceKind {
    // Un essai vérifie que le type générique existe ; le premier type n'est là que pour ne jamais paniquer.
    find(kind).or_else(|| find(GENERIC)).unwrap_or(&DEVICES[0])
}

/// Le dessin d'un type ; celui du type générique s'il est inconnu.
pub fn icon_svg(kind: &str) -> &'static str {
    find_or_generic(kind).svg
}

/// La couleur dominante d'un dessin ; celle du type générique s'il est inconnu.
pub fn flat_color(kind: &str) -> [u8; 3] {
    find_or_generic(kind).color
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_types_de_kyfrev_sont_tous_la() {
        assert_eq!(all().len(), 52);
        assert_eq!(INDEX.len(), 52);
        assert!(find(GENERIC).is_some());
        assert!(all().iter().all(|device| !device.name.is_empty()));
    }

    fn found(text: &str) -> Vec<&str> {
        search(text).map(|device| device.key).collect()
    }

    /// Critères 3 et 4 de l'ajout.
    #[test]
    fn un_type_se_cherche_sans_casse_ni_accents() {
        assert_eq!(found("COEUR"), ["switch-coeur"]);
        assert_eq!(found("cœur"), ["switch-coeur"]);
        // « Borne » n'est que dans le nom court, « accès » que dans le nom entier.
        assert_eq!(found("borne"), ["point-acces"]);
        assert_eq!(found(" d'acces  POINT "), ["point-acces"]);
        assert_eq!(found("load balancer"), ["repartiteur"]);
        assert!(found("zzz").is_empty());
        assert_eq!(found("imp")[0], "imprimante");
        for text in ["SW", "switch"] {
            assert_eq!(found(text)[0], "switch");
        }
    }

    #[test]
    fn les_plus_courants_viennent_d_abord() {
        let all = found("  ");
        assert_eq!(all.len(), 52);
        let first = [
            "switch",
            "switch-coeur",
            "routeur",
            "pare-feu",
            "repartiteur",
            "point-acces",
        ];
        assert_eq!(all[..6], first);
        assert_eq!(
            all[12..16],
            [
                "internet",
                "cloud",
                "switch-non-administrable",
                "switch-distribution"
            ]
        );
    }

    /// Un nom d'office laisse la place d'un numéro, et chaque débit écrit dans le catalogue existe.
    #[test]
    fn chaque_type_a_de_quoi_en_poser_un() {
        for device in all() {
            assert!(
                !device.short.is_empty() && !device.prefix.is_empty(),
                "{}",
                device.key
            );
            assert!(device.prefix.chars().count() < 40, "{}", device.key);
            let ports = device.interfaces(|| ObjectId::new("i"));
            let rated: usize = device
                .ports
                .iter()
                .filter(|ports| ports.speed.is_some())
                .map(|ports| usize::from(ports.count))
                .sum();
            assert_eq!(
                ports.iter().filter(|port| port.speed.is_some()).count(),
                rated,
                "{}",
                device.key
            );
            assert_eq!(ports.len(), device.port_count());
            let names: std::collections::HashSet<_> = ports.iter().map(|port| &port.name).collect();
            assert_eq!(names.len(), ports.len(), "{}", device.key);
        }
    }

    #[test]
    fn chaque_dessin_occupe_une_vraie_place() {
        for device in all() {
            let [left, top, right, bottom] = device.extent;
            // Le trait du switch dépasse son carré d'un point.
            assert!(
                left < 32 && top < 32 && right > 32 && bottom > 32,
                "{}",
                device.key
            );
            assert!(right <= 65 && bottom <= 64, "{}", device.key);
        }
        assert_eq!(find("switch").unwrap().extent, [4, 21, 65, 50]);
    }

    #[test]
    fn un_type_inconnu_prend_le_dessin_generique() {
        assert_eq!(icon_svg("grille-pain"), icon_svg(GENERIC));
        assert_eq!(flat_color("grille-pain"), flat_color(GENERIC));
        assert_ne!(icon_svg("switch"), icon_svg(GENERIC));
    }

    #[test]
    fn chaque_dessin_se_lit_et_ne_depend_de_rien() {
        for device in all() {
            let drawing = roxmltree::Document::parse(device.svg).expect(device.key);
            let root = drawing.root_element();
            assert_eq!(root.attribute("viewBox"), Some("0 0 64 64"), "{}", device.key);
            assert!(root.children().any(|node| node.is_element()), "{}", device.key);
            for node in drawing.descendants().filter(|node| node.is_element()) {
                let tag = node.tag_name().name();
                assert!(
                    !["script", "image", "use", "style", "text", "foreignObject"].contains(&tag),
                    "{} : {tag}",
                    device.key
                );
                for attribute in node.attributes() {
                    let value = attribute.value();
                    assert!(
                        !value.contains("url(") || value == "url(#dalle)",
                        "{} : {value}",
                        device.key
                    );
                }
            }
            let used = device.svg.contains("url(#dalle)");
            assert_eq!(used, device.svg.contains("id=\"dalle\""), "{}", device.key);
        }
    }
}
