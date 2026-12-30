//! Renommer : le critère 10 de la spécification.

use crate::{done, id, line, names, refused, rename};
use kyf_edit::{Ids, Refusal};
use kyf_model::MAX_NAME;

#[test]
fn un_nom_est_garde_sans_espaces_autour() {
    let start = line();
    for (typed, kept) in [
        ("SW-Core", "SW-Core"),
        ("  SW-Core  ", "SW-Core"),
        ("SW\u{200b}\tCore\r\n", "SW Core"),
        ("\u{202e}SW\u{0}Core", "SW Core"),
        // Un nom déjà pris est accepté.
        ("SW 1", "SW 1"),
        (&"é".repeat(MAX_NAME), &"é".repeat(MAX_NAME)),
    ] {
        let (next, report) = done(&start, &rename("c", typed), &mut Ids::seeded(1));
        assert_eq!(names(&next)[2], kept);
        assert_eq!(report.renamed.as_deref(), Some(kept));
        // Rien d'autre ne change, et le rang reste.
        let mut same = next.devices()[2].clone();
        same.name = "SW 3".to_owned();
        assert_eq!(same, start.devices()[2]);
        assert_eq!(
            (next.links(), next.aggregates()),
            (start.links(), start.aggregates())
        );
    }
    // Le verrou ne tient que la place.
    assert!(start.devices()[1].locked);
    assert_eq!(
        names(&done(&start, &rename("b", "Cave"), &mut Ids::seeded(1)).0)[1],
        "Cave"
    );
}

#[test]
fn le_meme_nom_ne_fait_aucun_pas() {
    let start = line();
    for typed in ["SW 3", " SW  3 "] {
        let transaction = kyf_edit::plan(&start, &rename("c", typed), &mut Ids::seeded(1)).unwrap();
        assert_eq!(transaction, kyf_edit::Transaction::default());
    }
}

#[test]
fn un_nom_impossible_est_refuse() {
    let start = line();
    for typed in ["", "  \t", "\u{200b}\u{feff}", "\u{7}", "\u{ad} \u{3164}\u{2800}"] {
        assert_eq!(
            refused(&start, &rename("c", typed)),
            Refusal::EmptyName,
            "{typed:?}"
        );
    }
    assert_eq!(
        refused(&start, &rename("c", &"é".repeat(MAX_NAME + 1))),
        Refusal::NameTooLong
    );
    // Un câble ni un agrégat n'ont de nom à changer.
    for other in ["z", "ab", "po"] {
        assert_eq!(
            refused(&start, &rename(other, "X")),
            Refusal::UnknownObject(id(other))
        );
    }
    assert_eq!(Refusal::EmptyName.to_string(), "EDT-005 : nom vide");
}
