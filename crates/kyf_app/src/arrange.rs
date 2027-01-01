//! Ce que le menu « Réorganiser » dit et fait. Aucune bibliothèque d'interface ici.

use crate::details::{READ_ONLY, quoted};
use crate::session::{Refused, Session};
use crate::texts::{self, Notice, count};
use kyf_edit::{Arrange, Command, Refusal};
use kyf_model::ObjectId;
use std::collections::HashSet;

/// Le nom du menu.
pub const NAME: &str = "Réorganiser";
/// Ses lignes, dans l'ordre.
pub const LINES: [(Arrange, &str); 3] = [
    (Arrange::Row, "Aligner en ligne"),
    (Arrange::Column, "Aligner en colonne"),
    (Arrange::Spread, "Espacer également"),
];
/// Quand il n'y a pas de quoi aligner.
const NONE: &str = "Choisissez d'abord deux équipements, ou trois pour espacer.";
/// Quand il n'y a pas de quoi espacer.
const PAIR: &str = "Choisissez un troisième équipement pour espacer.";
/// Combien de noms une phrase cite, au plus.
const MOST: usize = 3;

/// Combien d'équipements il y a dans ce qui est choisi, ou de zones s'il n'y a pas d'équipement. Les câbles ne comptent pas.
pub fn devices(session: &Session, chosen: &[ObjectId]) -> usize {
    let document = session.document();
    match chosen.iter().filter(|id| document.rank(id).is_some()).count() {
        0 => areas(session, chosen),
        devices => devices,
    }
}

fn areas(session: &Session, chosen: &[ObjectId]) -> usize {
    let chosen: HashSet<&ObjectId> = chosen.iter().collect();
    let areas = session.sheet().areas().iter();
    areas.filter(|area| chosen.contains(&area.id)).count()
}

/// Vrai si ce sont des zones que l'on range, chacune avec ce qu'elle contient.
pub fn moves_areas(session: &Session, chosen: &[ObjectId]) -> bool {
    let document = session.document();
    chosen.iter().all(|id| document.rank(id).is_none()) && areas(session, chosen) > 0
}

/// Ce que le menu concerne : tant d'équipements, ou de zones. `None` : il n'y a pas de quoi ranger.
pub fn title(devices: usize, are_areas: bool) -> Option<String> {
    let all = match are_areas {
        true => "zones choisies",
        false => "équipements choisis",
    };
    (devices >= Arrange::Row.least()).then(|| format!("Les {} {all}", count(devices)))
}

/// Pourquoi cette ligne ne sert pas, avec tant d'équipements choisis. `None` : elle sert.
pub fn why(how: Arrange, devices: usize, changes: bool) -> Option<&'static str> {
    if !changes {
        Some(READ_ONLY)
    } else if devices >= how.least() {
        None
    } else if devices < Arrange::Row.least() {
        Some(NONE)
    } else {
        Some(PAIR)
    }
}

/// Range ces objets, en un seul pas. Rend ce qui s'en dit ; déjà rangés, rien ne change.
pub fn play(session: &mut Session, objects: Vec<ObjectId>, how: Arrange) -> Result<Notice, Refused> {
    let are_areas = moves_areas(session, &objects);
    let is_done = session.play(&Command::Arrange { objects, how })?.is_none();
    let said = match (how, is_done) {
        (Arrange::Row, false) if are_areas => "Zones alignées en ligne.",
        (Arrange::Column, false) if are_areas => "Zones alignées en colonne.",
        (Arrange::Spread, false) if are_areas => "Zones espacées à égale distance.",
        (Arrange::Row | Arrange::Column, true) => "Déjà aligné.",
        (Arrange::Spread, true) => "Déjà espacé.",
        (Arrange::Row, false) => "Équipements alignés en ligne.",
        (Arrange::Column, false) => "Équipements alignés en colonne.",
        (Arrange::Spread, false) => "Équipements espacés à égale distance.",
    };
    Ok(texts::plain(said.to_owned()))
}

/// Pourquoi rien n'a bougé. `None` : ce refus n'est pas d'ici.
pub(crate) fn refusal(refusal: &Refusal) -> Option<String> {
    Some(match refusal {
        Refusal::TooFew { least } if *least > Arrange::Row.least() => PAIR.to_owned(),
        Refusal::TooFew { .. } => NONE.to_owned(),
        Refusal::Touching { devices } => still(&format!("{} se toucheraient", names(devices))),
        Refusal::LockedApart { how, devices } => {
            let apart = match how {
                Arrange::Column => "colonnes",
                _ => "lignes",
            };
            still(&format!(
                "{} sont verrouillés sur des {apart} différentes",
                names(devices)
            ))
        }
        Refusal::LockedBetween { devices } => {
            let are = if devices.len() > 1 {
                "sont verrouillés"
            } else {
                "est verrouillé"
            };
            still(&format!("{} {are} au milieu", names(devices)))
        }
        _ => return None,
    })
}

/// La fin de ces phrases : rien n'a changé.
fn still(why: &str) -> String {
    format!("{why}\u{a0}: rien n'a bougé.")
}

/// Des noms d'équipements dans une phrase : « A, B et C », « A, B et 4 autres ».
fn names(all: &[String]) -> String {
    let shown = if all.len() > MOST { MOST - 1 } else { all.len() };
    let mut names: Vec<String> = all[..shown].iter().map(|name| own(name)).collect();
    let last = if all.len() > shown {
        Some(format!("{} autres", count(all.len() - shown)))
    } else {
        names.pop()
    };
    let last = last.unwrap_or_default();
    if names.is_empty() {
        last
    } else {
        format!("{} et {last}", names.join(", "))
    }
}

fn own(name: &str) -> String {
    let name = quoted(name);
    texts::named(&name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{Device, DeviceSize, Document, Position};

    fn open(places: &[(f64, f64)]) -> (Session, Vec<ObjectId>) {
        let device = |(rank, (x, y)): (usize, &(f64, f64))| {
            let name = format!("SW-{rank}");
            Device::new(ObjectId::new(&name), "switch", name, Position { x: *x, y: *y })
        };
        let devices: Vec<Device> = places.iter().enumerate().map(device).collect();
        let all = devices.iter().map(|device| device.id.clone()).collect();
        (
            Session::new(Document::new("Plan", devices, Vec::new()).unwrap()),
            all,
        )
    }

    #[test]
    fn ranger_fait_un_pas_et_le_refaire_n_en_fait_aucun() {
        let (mut session, all) = open(&[(0.0, 0.0), (200.0, 30.0), (900.0, 60.0)]);
        let before = session.document().clone();
        for (how, done, already) in [
            (Arrange::Row, "Équipements alignés en ligne.", "Déjà aligné."),
            (
                Arrange::Spread,
                "Équipements espacés à égale distance.",
                "Déjà espacé.",
            ),
        ] {
            assert_eq!(play(&mut session, all.clone(), how).unwrap().to_string(), done);
            let kept = session.document().clone();
            assert_eq!(play(&mut session, all.clone(), how).unwrap().to_string(), already);
            assert_eq!(*session.document(), kept);
        }
        session.undo().unwrap();
        session.undo().unwrap();
        assert_eq!(*session.document(), before);
        assert!(!session.can_undo());
    }

    #[test]
    fn un_refus_nomme_les_equipements_et_rien_ne_bouge() {
        let (mut session, all) = open(&[(0.0, 0.0), (10.0, 300.0)]);
        let before = session.document().clone();
        let refused = play(&mut session, all.clone(), Arrange::Row).unwrap_err();
        assert_eq!(
            texts::refused(&refused).to_string(),
            "SW-1 et SW-0 se toucheraient\u{a0}: rien n'a bougé."
        );
        session.freeze(true);
        assert_eq!(play(&mut session, all, Arrange::Row), Err(Refused::ReadOnly));
        assert_eq!(*session.document(), before);
        assert!(!session.can_undo());
    }

    #[test]
    fn chaque_refus_a_sa_phrase() {
        let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let long = "n".repeat(80);
        for (refusal, said) in [
            (Refusal::TooFew { least: 2 }, NONE),
            (Refusal::TooFew { least: 3 }, PAIR),
            (
                Refusal::LockedApart {
                    how: Arrange::Row,
                    devices: list(&["A", "B", "C"]),
                },
                "A, B et C sont verrouillés sur des lignes différentes\u{a0}: rien n'a bougé.",
            ),
            (
                Refusal::LockedApart {
                    how: Arrange::Column,
                    devices: list(&["A", " ", "C", "D", "E"]),
                },
                "A, Équipement sans nom et 3 autres sont verrouillés sur des colonnes différentes\u{a0}: rien n'a bougé.",
            ),
            (
                Refusal::LockedBetween {
                    devices: list(&["A"]),
                },
                "A est verrouillé au milieu\u{a0}: rien n'a bougé.",
            ),
            (
                Refusal::LockedBetween {
                    devices: list(&["A", "B"]),
                },
                "A et B sont verrouillés au milieu\u{a0}: rien n'a bougé.",
            ),
        ] {
            let refused = Refused::Command(refusal);
            assert_eq!(texts::refused(&refused).to_string(), said);
        }
        let touching = Refusal::Touching {
            devices: [long.clone(), "B\u{202e}\nC".to_owned()],
        };
        let said = refusal(&touching).unwrap();
        assert!(said.contains('…') && !said.contains(&long) && !said.contains(['\n', '\u{202e}']));
    }

    #[test]
    fn une_ligne_grisee_dit_pourquoi() {
        for (devices, row, spread) in [
            (0, Some(NONE), Some(NONE)),
            (1, Some(NONE), Some(NONE)),
            (2, None, Some(PAIR)),
            (3, None, None),
        ] {
            assert_eq!(why(Arrange::Row, devices, true), row);
            assert_eq!(why(Arrange::Column, devices, true), row);
            assert_eq!(why(Arrange::Spread, devices, true), spread);
            assert_eq!(why(Arrange::Spread, devices, false), Some(READ_ONLY));
        }
        assert_eq!(title(1, false), None);
        assert_eq!(title(3, false).unwrap(), "Les 3 équipements choisis");
    }

    /// « Se toucher » se mesure sur ce qui se dessine.
    #[test]
    fn la_taille_d_un_equipement_est_celle_de_son_dessin() {
        for size in [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large] {
            assert!(
                (kyf_edit::side(size) - kyf_layout::side(size)).abs() < 1e-9,
                "{size:?}"
            );
        }
    }
}
