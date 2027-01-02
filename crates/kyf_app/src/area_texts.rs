//! Ce que l'application dit des zones.

use crate::details::COLORS as VLAN;
use crate::details::shade;
use crate::plan::Version;
use crate::texts::{self, Notice, count, plain};
use kyf_edit::{Refusal, Report};
use kyf_layout::area_token;
use kyf_model::{Area, AreaKind, AreaShape, Color, Document, MAX_AREA_NAME, ObjectId};
use std::collections::HashSet;

/// Les sortes que l'on propose, dans l'ordre du menu. Un fichier peut en avoir une cinquième, un simple groupe.
pub const KINDS: [AreaKind; 4] = [AreaKind::Site, AreaKind::Building, AreaKind::Room, AreaKind::Zone];

/// Le bouton et le menu qui tracent une zone.
pub const NAME: &str = "Zone";
/// Le titre du menu, puis le même quand on peut aussi entourer.
pub const TRACE: &str = "Tracer une zone";
/// Voir [`TRACE`].
pub const OR_TRACE: &str = "Ou tracer une zone";
/// Le choix de la sorte, et celui de la forme.
pub const KIND: &str = "Sorte de zone";
/// Voir [`KIND`].
pub const SHAPE: &str = "Forme";
/// Les deux formes.
pub const SHAPES: [(AreaShape, &str); 2] = [
    (AreaShape::Rectangle, "Rectangle"),
    (AreaShape::Rounded, "Arrondi"),
];
/// Garder une zone à sa place, ou la libérer.
pub const LOCK: &str = "Verrouiller sa place";
/// Voir [`LOCK`].
pub const UNLOCK: &str = "Déverrouiller sa place";
/// Choisir ce qui est dans une zone.
pub const CONTENT: &str = "Choisir ce qu'elle contient";
/// Les couleurs proposées, dans l'ordre du menu : les sept des VLAN.
pub const COLORS: [(Color, &str); 7] = [VLAN[6], VLAN[0], VLAN[1], VLAN[3], VLAN[2], VLAN[4], VLAN[5]];

/// Le rang dans [`COLORS`] de la couleur qui se voit. `None` : un fichier en a une autre.
pub fn color_rank(area: &Area) -> Option<usize> {
    let own = area_token(area);
    COLORS.iter().position(|(color, _)| shade(*color) == own)
}

/// « Sorte : salle ».
pub fn kind_of(area: &Area) -> String {
    format!("Sorte : {}", kind(area.kind).to_lowercase())
}

/// « Couleur : violet ».
pub fn color_of(area: &Area) -> String {
    let name = color_rank(area).and_then(|rank| COLORS.get(rank));
    let name = name.map_or_else(|| "autre".to_owned(), |(_, name)| name.to_lowercase());
    format!("Couleur : {name}")
}

/// Le nom d'une sorte ; c'est aussi celui d'une zone neuve.
pub fn kind(kind: AreaKind) -> &'static str {
    match kind {
        AreaKind::Zone => "Zone",
        AreaKind::Site => "Site",
        AreaKind::Building => "Bâtiment",
        AreaKind::Room => "Salle",
        AreaKind::Group => "Groupe",
    }
}

/// Ce qui se fait de l'outil en main.
pub fn armed(own: AreaKind) -> Notice {
    plain(format!(
        "{} : tracez le cadre, ou cliquez. Échap pour renoncer.",
        kind(own)
    ))
}

/// La première ligne du menu, quand des équipements sont choisis.
pub fn surround(names: &[&str]) -> String {
    match names {
        [name] => format!("Entourer {}", texts::named(name)),
        names => format!("Entourer les {} équipements", count(names.len())),
    }
}

/// Le nom d'une zone dans une phrase.
pub fn name(area: &Area) -> &str {
    named(&area.name)
}

/// Le même, à partir du nom seul.
pub(crate) fn named(name: &str) -> &str {
    if name.trim().is_empty() {
        "Zone sans nom"
    } else {
        name
    }
}

/// « 1 note retirée », « 3 notes retirées ».
pub(crate) fn notes(number: usize) -> String {
    match number {
        1 => "1 note retirée".to_owned(),
        _ => format!("{} notes retirées", count(number)),
    }
}

/// Ce qui est parti en plus des équipements ou des câbles : « 2 zones sont retirées aussi. ». Vide si rien d'autre n'est parti.
pub(crate) fn also(report: &Report) -> String {
    let areas = match report.areas.len() {
        0 => String::new(),
        1 => " 1 zone est retirée aussi.".to_owned(),
        areas => format!(" {} zones sont retirées aussi.", count(areas)),
    };
    areas + &also_notes(report)
}

/// Pareil, pour les notes seules : « 2 notes retirées. ».
pub(crate) fn also_notes(report: &Report) -> String {
    match report.notes {
        0 => String::new(),
        own => format!(" {}.", notes(own)),
    }
}

/// Près du pointeur, pendant que l'on déplace une zone. `None` : rien ne la suit.
pub fn following(document: &Document, carried: &[ObjectId]) -> Option<String> {
    let devices = carried.iter().filter(|id| document.rank(id).is_some()).count();
    let carried: HashSet<&ObjectId> = carried.iter().collect();
    let areas = document
        .areas()
        .iter()
        .filter(|area| carried.contains(&area.id))
        .count();
    let notes = document.notes().iter();
    let notes = notes.filter(|note| carried.contains(&note.id)).count();
    let what = match (devices, areas, notes) {
        (0, 0, 0) => return None,
        (1, 0, 0) => "1 équipement suit".to_owned(),
        (devices, 0, 0) => format!("{} équipements suivent", count(devices)),
        (0, 1, 0) => "1 zone suit".to_owned(),
        (0, areas, 0) => format!("{} zones suivent", count(areas)),
        (0, 0, 1) => "1 note suit".to_owned(),
        (0, 0, notes) => format!("{} notes suivent", count(notes)),
        (devices, areas, notes) => format!("{} objets suivent", count(devices + areas + notes)),
    };
    Some(format!("{what}. Alt : la zone seule."))
}

/// Une zone vient d'être déplacée, et ceci n'a pas bougé, parce que verrouillé. `None` : tout a bougé.
pub fn stayed(area: &Area, locked: &[String], now: Version) -> Option<Notice> {
    let text = match locked {
        [] => return None,
        [one] => format!(
            " déplacée. {} est verrouillé : il n'a pas bougé.",
            texts::named(one)
        ),
        all => format!(
            " déplacée. {} objets sont verrouillés : ils n'ont pas bougé.",
            count(all.len())
        ),
    };
    Some(Notice {
        before: "",
        name: Some(name(area).to_owned()),
        text,
        undoes: Some(now),
        removes: false,
    })
}

/// On tire une zone verrouillée : elle ne bouge pas.
pub fn is_locked(area: &Area) -> Notice {
    Notice {
        before: "",
        name: Some(name(area).to_owned()),
        text: " est verrouillée : elle ne bouge pas.".to_owned(),
        undoes: None,
        removes: false,
    }
}

/// Une zone, telle que la dit le lecteur d'écran : « Salle serveurs, salle, 3 équipements, verrouillée, choisie ».
pub(crate) fn spoken(area: &Area, devices: usize, chosen: bool) -> String {
    let devices = match devices {
        0 => "vide".to_owned(),
        1 => "1 équipement".to_owned(),
        devices => format!("{} équipements", count(devices)),
    };
    let own = kind(area.kind).to_lowercase();
    let mut parts = vec![name(area), &own, &devices];
    parts.extend(area.locked.then_some("verrouillée"));
    parts.extend(chosen.then_some("choisie"));
    parts.join(", ")
}

pub(crate) fn refusal(refusal: &Refusal) -> Option<String> {
    matches!(refusal, Refusal::AreaNameTooLong)
        .then(|| format!("Un nom de zone a {MAX_AREA_NAME} caractères au plus."))
}
