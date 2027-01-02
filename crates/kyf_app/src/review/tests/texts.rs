use super::super::texts::*;
use super::{device, planche, whole};
use crate::review::{Outages, Review};
use kyf_model::{Document, Interface};

fn bare(outages: Outages) -> Review {
    Review {
        findings: Vec::new(),
        ignored: Vec::new(),
        unsaid: Vec::new(),
        outages,
        is_part: false,
    }
}

/// « Quatre choses » quand les pannes sont vues, trois sinon, et l'explication avec.
#[test]
fn une_liste_vide_dit_ce_qui_est_verifie() {
    for outages in [
        Outages::Checked,
        Outages::NoInternet,
        Outages::Unlinked,
        Outages::Elsewhere,
    ] {
        let (start, all) = checks(outages);
        let is_whole = outages == Outages::Checked;
        let (count, word) = if is_whole { (4, "quatre") } else { (3, "trois") };
        assert_eq!(all.len(), count);
        assert_eq!(start, format!("kyfTopo vérifie {word} choses :"));
        assert!(all[count - 1].ends_with('.') && all[..count - 1].iter().all(|one| one.ends_with(';')));
        assert_eq!(super::super::texts::outages(&bare(outages)).is_none(), is_whole);
        let own = bare(outages);
        let start = format!("Rien trouvé parmi les {word} vérifications.");
        assert_eq!(said(&own), start);
        let cites = |review: &Review| foot(review).contains("points uniques de panne");
        assert_eq!(cites(&own), is_whole);
        let part = Review { is_part: true, ..own };
        assert_eq!(said(&part), format!("{start} {PART}"));
        assert_eq!(cites(&part), is_whole);
        // Il est peut-être sur l'autre page : rien ne dit de l'ajouter ici.
        let why = super::super::texts::outages(&part).unwrap_or_default();
        assert!(!why.contains("Ajoutez"), "{why}");
        assert_eq!(why.contains("pas sur cette page"), outages == Outages::NoInternet);
    }
}

/// Un seul conseil, quel que soit le nombre d'agrégats, et jamais rien quand tout est dit.
#[test]
fn une_negociation_absente_n_est_qu_un_conseil() {
    assert_eq!(unsaid(0), None);
    assert_eq!(
        unsaid(1).as_deref(),
        Some(
            "Négociation non précisée sur 1 agrégat : pour le vérifier aussi, choisissez-la dans « Agrégats »."
        )
    );
    assert!(unsaid(4).unwrap().contains("sur 4 agrégats : pour les vérifier"));
}

#[test]
fn les_points_se_comptent_et_se_lisent() {
    let badges = [0, 1, 99, 100, 1_500].map(badge);
    let wanted = [None, Some("1"), Some("99"), Some("99+"), Some("99+")];
    assert_eq!(badges.each_ref().map(Option::as_deref), wanted);
    assert_eq!(button(Some(3)), "Revue, 3 points à vérifier");
    assert_eq!(tip(Some(120)), "Revue\u{a0}: 120 points à vérifier");
    for points in [None, Some(0)] {
        assert_eq!((button(points).as_str(), tip(points).as_str()), (NAME, TIP));
    }
    assert_eq!(counted(1), "1 point à vérifier");
    assert_eq!(counted(1_500), "1\u{202f}500 points à vérifier");
    assert_eq!(place(0, 3), "1 sur 3");
    let review = whole(planche());
    assert_eq!(said(&review), "3 points à vérifier.");
    assert_eq!(
        spoken(1, &review.findings[1]),
        "2, Cohérence. Câble « 1/5 — 1/25 » : VLAN différents aux extrémités. Entre SW-Core et SW-Etage2. Tagués 10,30,99 d'un côté, 10,99 de l'autre : le VLAN 30 ne passe pas."
    );
    assert!(spoken(2, &review.findings[2]).contains("PC-201. Deux équipements"));
}

/// « Internet » relié seulement à une autre page : ce n'est pas qu'il manque un câble. Et le pied dit que la revue ne voit que celle-ci.
#[test]
fn une_autre_page_se_dit() {
    let of = |internet: bool, box_: bool| {
        let mut devices = vec![device("internet", "I"), device("switch", "S")];
        for (device, leaves) in devices.iter_mut().zip([internet, box_]) {
            let port = Interface::new(super::id("p"), "1");
            device.interfaces.push(Interface {
                wired_elsewhere: leaves,
                ..port
            });
        }
        whole(Document::new("Essai", devices, Vec::new()).unwrap())
    };
    for (internet, switch, outages) in [
        (false, false, Outages::Unlinked),
        (false, true, Outages::Unlinked),
        (true, false, Outages::Elsewhere),
    ] {
        let review = of(internet, switch);
        assert_eq!(review.outages, outages);
        assert_eq!(review.is_part, internet || switch);
        let ends = if review.is_part {
            "qui ne s'accordent pas, sur cette page."
        } else {
            "qui ne s'accordent pas."
        };
        assert!(foot(&review).ends_with(ends));
    }
}
