use super::*;
use crate::samples;
use crate::session::{Refused, Session};
use kyf_format::{Access, Kept};
use kyf_model::{Cabling, Position};
use std::collections::HashSet;

/// Tous les réglages possibles.
fn every() -> Vec<LabelSettings> {
    let flags = [false, true];
    let vlans = [VlanLabels::Hidden, VlanLabels::Modes, VlanLabels::All];
    let mut all = Vec::new();
    for (ports, addresses) in flags.into_iter().flat_map(|one| flags.map(|two| (one, two))) {
        for (bundle_speeds, compact) in flags.into_iter().flat_map(|one| flags.map(|two| (one, two))) {
            all.extend(vlans.map(|vlans| LabelSettings {
                ports,
                vlans,
                addresses,
                bundle_speeds,
                compact,
            }));
        }
    }
    all
}

/// Un siège où un câble a sa forme et ses ports à lui, et un autre des plis posés à la main.
fn office(labels: LabelSettings, cabling: Cabling) -> Document {
    let document = samples::siege().unwrap();
    let mut links = document.links().to_vec();
    links[0].shape = Some(CableShape::Curved);
    links[0].shows_ports = Some(true);
    links[1].waypoints = vec![Position { x: 12.5, y: -40.0 }];
    links[2].bend = Some(14.0);
    let made = Document::new(document.title(), document.devices().to_vec(), links).unwrap();
    let made = made.with_vlans(document.vlans().to_vec()).unwrap();
    made.with_labels(labels).with_cabling(cabling)
}

/// Les ports et les débits que le plan écrit.
fn texts(session: &Session) -> HashSet<String> {
    let document = session.document();
    let layout = kyf_layout::layout(document);
    let labels = kyf_layout::cable_labels(document, &layout);
    let ports = labels.iter().flat_map(|label| label.ports.iter().flatten());
    ports.flat_map(|port| port.lines.clone()).collect()
}

#[test]
fn un_schema_neuf_est_a_tout() {
    assert_eq!(Level::of(LabelSettings::default()), Some(Level::All));
}

#[test]
fn chaque_niveau_depuis_chaque_melange_se_defait_d_un_pas() {
    let combed = Cabling {
        shape: CableShape::Angled,
        combed: true,
    };
    assert_eq!(every().len(), 48);
    for before in every() {
        for level in Level::ALL {
            let mut session = Session::new(office(before, combed));
            let document = session.document().clone();
            let changed = session.play(&level.command(&document)).unwrap().is_some();
            let after = session.document().labels();
            assert_eq!(Level::of(after), Some(level), "{before:?}");
            assert!(!after.compact && after.bundle_speeds == before.bundle_speeds);
            assert_eq!(changed, before != after);
            // Rien d'autre que les étiquettes ne change.
            assert_eq!(session.document().clone().with_labels(before), document);
            assert_eq!(session.undo().unwrap(), changed);
            assert_eq!(*session.document(), document);
            assert!(!session.can_undo());
        }
    }
}

#[test]
fn seuls_les_trois_niveaux_ne_sont_pas_un_melange() {
    let known = every().into_iter().filter(|labels| Level::of(*labels).is_some());
    // Chacun avec et sans le débit des faisceaux.
    assert_eq!(known.count(), 6);
    assert!(
        every()
            .iter()
            .filter(|labels| labels.compact)
            .all(|labels| Level::of(*labels).is_none())
    );
}

#[test]
fn un_melange_se_decrit_par_ce_qui_le_distingue_de_tout() {
    let labels = |ports, vlans, addresses, compact| {
        mixed(LabelSettings {
            ports,
            vlans,
            addresses,
            compact,
            bundle_speeds: false,
        })
    };
    use VlanLabels::{All, Hidden, Modes};
    for (labels, text) in [
        (
            labels(true, All, false, false),
            "Tous les VLAN, sans les adresses",
        ),
        (labels(true, All, true, false), "Tous les VLAN"),
        (labels(true, Hidden, true, false), "Sans les VLAN"),
        (labels(true, Modes, false, false), "Sans les adresses"),
        (
            labels(false, Modes, false, false),
            "Sans les adresses ni les ports",
        ),
        (
            labels(true, Hidden, false, false),
            "Sans les adresses ni les VLAN",
        ),
        (labels(false, Hidden, true, false), "Sans les VLAN ni les ports"),
        (
            labels(false, All, false, false),
            "Tous les VLAN, sans les adresses ni les ports",
        ),
        (labels(true, Modes, true, true), "Étiquettes courtes"),
        (
            labels(false, Hidden, false, true),
            "Étiquettes courtes, sans les adresses",
        ),
    ] {
        assert_eq!(labels, text);
    }
    // Aucun ne reste sans description.
    for labels in every().into_iter().filter(|labels| Level::of(*labels).is_none()) {
        assert!(!mixed(labels).is_empty(), "{labels:?}");
        assert!(says(labels).starts_with("Réglé dans le fichier\u{a0}: "));
    }
}

#[test]
fn changer_de_forme_garde_le_peigne_les_plis_et_les_formes_a_part() {
    let combed = Cabling {
        shape: CableShape::Angled,
        combed: true,
    };
    let mut session = Session::new(office(LabelSettings::default(), combed));
    let before = session.document().clone();
    for (shape, _) in [SHAPES[2], SHAPES[0]] {
        assert!(session.play(&shape_command(shape)).unwrap().is_some());
        assert_eq!(session.document().cabling(), Cabling { shape, ..combed });
        assert_eq!(session.document().links(), before.links());
        assert_eq!(session.document().devices(), before.devices());
        // La même encore : aucun pas.
        assert_eq!(session.play(&shape_command(shape)), Ok(None));
    }
    // Revenir à la forme d'avant rend tout, plis compris.
    session.play(&shape_command(CableShape::Angled)).unwrap();
    assert_eq!(*session.document(), before);
    for _ in 0..3 {
        assert!(session.undo().unwrap());
    }
    assert!(!session.can_undo() && *session.document() == before);
}

#[test]
fn en_lecture_seule_rien_ne_change() {
    let document = office(LabelSettings::default(), Cabling::default());
    let memory = Session::new(document.clone()).saving().memory;
    let mut frozen = Session::new(document.clone());
    frozen.freeze(true);
    let newer = Session::reopened(document.clone(), &memory, Kept::default(), Access::TooMuchUnknown);
    for mut session in [frozen, newer] {
        assert!(!session.changes());
        for level in Level::ALL {
            let refused = session.play(&level.command(&document));
            assert_eq!(refused, Err(Refused::ReadOnly));
        }
        for (shape, _) in SHAPES {
            assert_eq!(session.play(&shape_command(shape)), Err(Refused::ReadOnly));
        }
        assert!(*session.document() == document && !session.can_undo());
    }
    assert!(Session::new(document).changes());
}

#[test]
fn les_cables_qui_gardent_leurs_ports_se_comptent() {
    let said = |level: Level, change: fn(&mut [Link])| {
        let document = samples::siege().unwrap();
        let mut links = document.links().to_vec();
        change(&mut links);
        let made = Document::new("Siège", document.devices().to_vec(), links).unwrap();
        let session = Session::new(made.with_labels(level.over(LabelSettings::default())));
        let said = still_shown(session.document());
        // La phrase dit vrai : le plan en écrit encore, ou n'en écrit aucun.
        assert_eq!(said.is_some() || level == Level::All, !texts(&session).is_empty());
        said
    };
    let two = |links: &mut [Link]| {
        links[0].shows_ports = Some(true);
        links[1].shows_ports = Some(true);
        links[2].shows_ports = Some(false);
    };
    for level in [Level::Names, Level::Addresses] {
        assert_eq!(said(level, |_| ()), None);
        assert_eq!(
            said(level, |links| links[0].shows_ports = Some(true)).as_deref(),
            Some("1 câble montre encore ses ports.")
        );
        assert_eq!(
            said(level, two).as_deref(),
            Some("2 câbles montrent encore leurs ports.")
        );
    }
    assert_eq!(said(Level::All, two), None);
    // Un câble qui ne dit pas son port n'a rien à montrer.
    let bare = |links: &mut [Link]| {
        links[0].shows_ports = Some(true);
        (links[0].a.interface, links[0].b.interface) = (None, None);
    };
    assert_eq!(said(Level::Names, bare), None);
    // En étiquettes courtes, les ports sont cachés aussi.
    let compact = LabelSettings {
        compact: true,
        ..LabelSettings::default()
    };
    assert!(still_shown(&office(compact, Cabling::default())).is_some());
}

#[test]
fn un_niveau_ne_deplace_rien() {
    let document = office(LabelSettings::default(), Cabling::default());
    let routes = |labels| {
        let layout = kyf_layout::layout(&document.clone().with_labels(labels));
        let cables = layout.cables.iter();
        cables
            .map(|cable| format!("{:?}", cable.route))
            .collect::<Vec<_>>()
    };
    let first = routes(LabelSettings::default());
    for level in Level::ALL {
        assert_eq!(routes(level.over(LabelSettings::default())), first);
    }
}
