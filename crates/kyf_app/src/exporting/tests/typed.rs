//! La passerelle, les serveurs DNS et les notes techniques se tapent dans le tiroir : où vont-ils, et le dit-on ?

use super::*;
use crate::details::{DeviceText, Field};

const GATEWAY: &str = "10.88.1.254";
const DNS: &str = "10.88.1.53, 2001:db8:88::53";
const NOTES: &str = "Accès par SW-Témoin\nconsole en 10.88.1.9, badge tamanoir";
/// Ce qu'un masque d'adresses ne doit pas laisser.
const SECRETS: [&str; 3] = ["10.88.1", "2001:db8:88", "10.77.12"];

/// Le même schéma, ses trois champs tapés comme dans le tiroir.
fn typed() -> Document {
    let mut session = Session::new(telling());
    for (text, value) in [
        (DeviceText::Gateway, GATEWAY),
        (DeviceText::Dns, DNS),
        (DeviceText::Notes, NOTES),
    ] {
        let command = Field::Detail(text).command(&id("sw-témoin-0"), value).unwrap();
        assert!(session.play(&command).unwrap().is_some());
    }
    session.document().clone()
}

/// Chaque format et chacune des deux listes d'un CSV.
fn wishes(hidden: Hidden) -> impl Iterator<Item = Wish> {
    Format::ALL.into_iter().flat_map(move |format| {
        let own = wish(format, hidden);
        let more = (format == Format::Csv).then(|| Wish {
            listing: Listing::Addresses,
            ..own.clone()
        });
        [Some(own), more].into_iter().flatten()
    })
}

fn of(wish: Wish) -> Made {
    make(&subject(typed()), wish).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Seuls les deux fichiers qui se rouvrent les gardent.
fn keeps(wish: &Wish) -> bool {
    matches!(wish.format, Format::Kyftopo | Format::KyfRev)
}

#[test]
fn les_adresses_tapees_se_masquent_dans_chaque_format() {
    for hidden in [ADDRESSES, BOTH] {
        for wish in wishes(hidden) {
            let what = format!("{:?} {:?} {hidden:?}", wish.format, wish.listing);
            let made = of(wish);
            for secret in SECRETS {
                assert!(!holds(&made.bytes, secret), "{what} : {secret}");
            }
            assert!(made.left.is_empty(), "{what}");
        }
    }
    // Un nom d'équipement cité dans une note part avec les noms.
    for wish in wishes(NAMES) {
        let what = format!("{:?}", wish.format);
        assert!(!holds(&of(wish).bytes, "Témoin"), "{what}");
    }
}

/// Sans masque, le fichier les a et les compte, ou dit qu'il ne les a pas.
#[test]
fn ce_qui_est_tape_part_ou_son_absence_se_dit() {
    for wish in wishes(NOTHING) {
        let what = format!("{:?} {:?}", wish.format, wish.listing);
        let (is_kept, format, listing) = (keeps(&wish), wish.format, wish.listing);
        let made = of(wish);
        if format != Format::Png {
            for value in [GATEWAY, "10.88.1.53", "2001:db8:88::53", "tamanoir"] {
                assert_eq!(holds(&made.bytes, value), is_kept, "{what} : {value}");
            }
        }
        let lost = made.lacks.map(|own| own.whole).unwrap_or_default();
        let is_told = ["passerelles", "serveurs DNS", "notes d'équipements"].map(|name| lost.contains(name));
        let is_list = format == Format::Csv && listing == Listing::Addresses;
        let is_drawn = matches!(format, Format::DrawIo | Format::Visio);
        // Une liste d'adresses ne promet rien des équipements ; un dessin a sa phrase à lui pour tous les détails.
        assert_eq!(is_told, [!is_kept && !is_drawn && !is_list; 3], "{what} : {lost}");
        assert_eq!(
            made.changes.iter().any(|line| line == texts::NO_DETAILS),
            is_drawn,
            "{what}"
        );
        if is_kept {
            assert!(made.changes.iter().any(|line| line == texts::HIDDEN), "{what}");
        }
    }
}

/// Le reste d'une note ne se masque pas : c'est dit, là où elle part.
#[test]
fn une_note_encore_lisible_se_signale() {
    for wish in wishes(BOTH) {
        let (is_kept, what) = (keeps(&wish), format!("{:?} {:?}", wish.format, wish.listing));
        let has_bytes = wish.format != Format::Png;
        let made = of(wish);
        assert!(!has_bytes || holds(&made.bytes, "tamanoir") == is_kept, "{what}");
        let is_told = made.stays_whole.contains("les notes d'équipements et de câbles");
        assert_eq!(is_told, is_kept, "{what} : {}", made.stays_whole);
    }
}
