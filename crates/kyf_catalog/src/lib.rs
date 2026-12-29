//! Les types d'équipement et leurs dessins.
//!
//! Tout vient de `catalog/` : ajouter un type, c'est ajouter une ligne et un SVG, sans toucher au code. Les clés
//! sont celles de kyfRev, puisqu'elles sont dans ses fichiers.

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
    /// Clé de la famille : `reseau`, `serveurs`, `stockage`, `terminaux`, `infrastructure` ou `contexte`.
    pub category: &'static str,
    /// Le dessin, un SVG entier dans un carré de 64 sur 64.
    pub svg: &'static str,
    /// La couleur qui résume le dessin quand il est trop petit pour se lire.
    pub color: [u8; 3],
    /// Ce que le dessin occupe vraiment dans son carré : gauche, haut, droite, bas. Les câbles s'arrêtent là.
    pub extent: [u8; 4],
    /// Son nom s'écrit d'abord dessous, même si sa famille l'écrit à côté.
    pub name_below: bool,
}

include!(concat!(env!("OUT_DIR"), "/devices.rs"));

static INDEX: LazyLock<HashMap<&'static str, &'static DeviceKind>> =
    LazyLock::new(|| DEVICES.iter().map(|device| (device.key, device)).collect());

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
