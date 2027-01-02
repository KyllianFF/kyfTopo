//! Ce que l'on note d'un équipement : statut, importance, inventaire.

use crate::{done, id, idle, ids, office, refused};
use kyf_edit::{Command, Detail, DeviceText, Refusal};
use kyf_model::{Criticality, DeviceDetails, Document, MAX_DETAIL, MAX_LONG_DETAIL, Status, noted};

pub(crate) const TEXTS: [DeviceText; 13] = [
    DeviceText::Description,
    DeviceText::Vendor,
    DeviceText::Model,
    DeviceText::Serial,
    DeviceText::AssetTag,
    DeviceText::Site,
    DeviceText::Room,
    DeviceText::Rack,
    DeviceText::RackUnit,
    DeviceText::Warranty,
    DeviceText::Gateway,
    DeviceText::Dns,
    DeviceText::Notes,
];

fn set(objects: &str, detail: Detail) -> Command {
    Command::SetDetail {
        objects: ids(objects),
        detail,
    }
}

fn text(objects: &str, which: DeviceText, text: &str) -> Command {
    set(objects, Detail::Text(which, text.to_owned()))
}

fn read(document: &Document, rank: usize) -> DeviceDetails {
    document.devices()[rank]
        .details
        .as_deref()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn chaque_texte_va_dans_son_champ_et_se_retire() {
    let start = office();
    for which in TEXTS {
        let full = done(&start, &text("a", which, "  Baie  A \u{200b} "));
        let own = read(&full, 0);
        let filled = own.texts().into_iter().filter(|(.., text)| !text.is_empty());
        assert_eq!(filled.count(), 1, "{which:?}");
        assert_eq!(which.of(&own).trim_start(), "Baie A");
        assert_eq!(which.of(&own).starts_with(' '), which.is_long());
        // Vidé, l'équipement est comme avant : rien de vide ne s'enregistre.
        assert_eq!(done(&full, &text("a", which, " \n ")), start);
    }
}

#[test]
fn un_seul_pas_regle_plusieurs_equipements_meme_verrouilles() {
    let start = office();
    let down = done(&start, &set("a l1 b", Detail::Status(Status::Down)));
    let all = [0, 1, 2].map(|rank| read(&down, rank).status);
    assert_eq!(all, [Status::Down, Status::Down, Status::Active]);
    let both = done(
        &down,
        &set("b c", Detail::Criticality(Some(Criticality::Critical))),
    );
    assert_eq!(read(&both, 1).status, Status::Down);
    assert_eq!(read(&both, 2).criticality, Some(Criticality::Critical));
    let site = done(&both, &text("a b c", DeviceText::Site, "Nantes"));
    assert!((0..3).all(|rank| read(&site, rank).site == "Nantes"));
    idle(&start, &set("a", Detail::Status(Status::Active)));
    idle(&start, &set("l1", Detail::Status(Status::Down)));
    let gone = refused(&start, &set("a z", Detail::Status(Status::Down)));
    assert_eq!(gone, Refusal::UnknownObject(id("z")));
}

#[test]
fn une_description_garde_ses_lignes_et_un_texte_court_n_en_a_qu_une() {
    let start = office();
    let typed = "\r\nVentilateur bruyant.  \r\n\r\n  - ticket 12\u{202e}\r\n\n";
    let next = done(&start, &text("a", DeviceText::Description, typed));
    assert_eq!(
        read(&next, 0).description,
        "Ventilateur bruyant.\n\n  - ticket 12"
    );
    let next = done(&start, &text("a", DeviceText::Room, "Local\r\ndu 1er"));
    assert_eq!(read(&next, 0).room, "Local du 1er");
}

#[test]
fn un_texte_trop_long_est_refuse_entier() {
    let start = office();
    for which in TEXTS {
        let most = which.most();
        assert_eq!(
            most,
            if which.is_long() {
                MAX_LONG_DETAIL
            } else {
                MAX_DETAIL
            }
        );
        let full = done(&start, &text("a b", which, &"é".repeat(most)));
        assert_eq!(which.of(&read(&full, 1)).chars().count(), most);
        let why = refused(&start, &text("a b", which, &"é".repeat(most + 1)));
        assert_eq!((why.code(), why), ("EDT-044", Refusal::DetailTooLong { most }));
    }
}

/// Un texte d'un autre logiciel ne change pas parce que l'on est passé dessus.
#[test]
fn un_texte_pareil_a_l_oeil_reste_tel_quel() {
    let mut devices = office().devices().to_vec();
    devices[0].details = noted(DeviceDetails {
        vendor: " Cisco\u{200b}".to_owned(),
        notes: "à garder".to_owned(),
        ..DeviceDetails::default()
    });
    let start = Document::new("Essai", devices, vec![]).unwrap();
    idle(&start, &text("a", DeviceText::Vendor, "Cisco"));
    let next = done(&start, &text("a", DeviceText::Model, "C9200L"));
    let own = read(&next, 0);
    assert_eq!((&*own.vendor, &*own.notes), (" Cisco\u{200b}", "à garder"));
}
