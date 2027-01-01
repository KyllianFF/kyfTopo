//! Les adresses matérielles, les suites de nombres qui leur ressemblent, et les numéros de série courts.

use super::*;
use kyf_model::PortDetails;
use std::sync::Arc;

/// Ce texte, sans aucune adresse connue.
fn bare(text: &str) -> String {
    Mask::new(&plan("", &[]), ADDRESSES).text(text)
}

/// Le même, comme on le présente.
fn veil(text: &str) -> String {
    let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
    mask.veils = true;
    mask.text(text)
}

/// Un équipement de ce numéro de série, et un port de cette carte, s'il y en a.
fn noted(serial: &str, card: &str) -> Document {
    let mut device = Device::new(ObjectId::new("o"), "switch", "SW", Position::default());
    let own = DeviceDetails {
        serial: serial.to_owned(),
        ..DeviceDetails::default()
    };
    device.details = (!serial.is_empty()).then(|| Arc::new(own));
    let mut port = Interface::new(ObjectId::new("p"), "1");
    let own = PortDetails {
        macs: vec![card.to_owned()],
        ..PortDetails::default()
    };
    port.details = (!card.is_empty()).then(|| Arc::new(own));
    device.interfaces = vec![port];
    Document::new("", vec![device], Vec::new()).unwrap()
}

/// Ce texte, le numéro de série masqué, et ce qui s'y annonce encore.
fn numbered(serial: &str, text: &str) -> (String, usize) {
    let document = noted(serial, "");
    let mut mask = Mask::new(&document, Hidden::default()).with_numbers(&document);
    let out = mask.replacing(|own| own.text(text));
    (out, mask.left().len())
}

#[test]
fn un_export_masque_les_adresses_materielles() {
    let mut mask = Mask::new(&noted("", "02:00:5e:10:00:01"), ADDRESSES);
    for (text, wanted) in [
        ("carte 02:00:5e:10:00:01.", "carte Adresse 1."),
        ("carte 02-00-5E-10-00-01", "carte Adresse 1"),
        ("carte 0200.5e10.0001", "carte Adresse 1"),
        ("carte 02005E100001", "carte Adresse 1"),
        ("2:0:5e:10:0:1 sur eth0", "Adresse 1 sur eth0"),
        ("0x02005e100001", "Adresse 1"),
        ("02:00:5e:10:00:02, 0200.5e10.0002", "Adresse 2, Adresse 2"),
        ("10.0.0.1 02:00:5e:10:00:02", "Adresse 3 Adresse 2"),
        ("50:06:01:60:3b:a0:12:34", "Adresse 4"),
    ] {
        assert_eq!(mask.text(text), wanted, "{text}");
        assert!(mask.left().is_empty(), "{text}");
    }
    // Sans la case des adresses, elles restent.
    let text = "carte 02:00:5e:10:00:01";
    assert_eq!(Mask::new(&noted("", ""), NAMES).text(text), text);
}

/// Rien ne distingue douze chiffres d'un numéro de client, sauf s'ils sont l'adresse d'un port du schéma.
#[test]
fn douze_chiffres_ne_se_masquent_que_si_le_schema_les_connait() {
    for card in ["450122880012", "45-01-22-88-00-12", "4501.2288.0012"] {
        let mut mask = Mask::new(&noted("", card), ADDRESSES);
        for text in ["450122880012", "450122-880012", "45:01:22:88:00:12"] {
            assert_eq!(mask.text(text), "Adresse 1", "{card}, {text}");
        }
    }
    for text in ["450122880012", "450122-880012"] {
        assert_eq!((bare(text), veil(text)), (text.to_owned(), text.to_owned()));
    }
    // Une suite que le schéma connaît comme une adresse n'est plus ordinaire.
    let mut mask = Mask::new(&noted("", "10:20:30:40:50:60"), ADDRESSES);
    assert_eq!(mask.text("Ports 10-20-30-40-50-60"), "Ports Adresse 1");
}

/// Un nom ou une adresse IP qui finit au milieu d'une adresse matérielle n'en laisse rien passer.
#[test]
fn rien_ne_reste_d_une_adresse_collee_a_une_autre_valeur() {
    let mut mask = Mask::new(&plan("", &[("SW-02", "10.0.0.1")]), BOTH);
    for (text, wanted) in [
        ("SW-02-00-5e-10-00-01", "Équipement 1-Adresse 2"),
        ("10.0.0.1-02-00-5e-10-00-01", "Adresse 1-Adresse 2"),
        ("SW-02 02:00:5e:10:00:01", "Équipement 1 Adresse 2"),
    ] {
        assert_eq!(mask.text(text), wanted, "{text}");
    }
}

#[test]
fn une_suite_de_vlan_ou_de_ports_reste() {
    for text in [
        "VLAN 10 20 30 40 50 60",
        "Ports 01-02-03-04-05-06",
        "VLAN 10-20-30-40-50-60",
        "VLAN : 10-20-30-40-50-60-70-80",
        "vlans_10_20_30_40_50_60",
        "Trunk, VLAN autorisés 10 20 30 40 50 60",
        "10 20 30 40 50 60",
        "VLAN 10 20 30 40 50 60 de la baie",
        "VLAN 10 20 30 40 50 60, ports 01-02-03-04-05-06.",
        "VLAN 1000-1010-1020",
        "Ports 01-02-03-04",
        "Ports 1-2-3-4-5",
        "VLAN 10-20-30-40",
        "Ports 0100 0200 0300",
    ] {
        assert_eq!((&*veil(text), &*bare(text)), (text, text));
        let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
        mask.text(text);
        assert!(mask.left().is_empty(), "{text}");
    }
}

/// Dans le doute, elle s'efface : une fuite est pire qu'un mot masqué en trop.
#[test]
fn une_suite_douteuse_se_masque() {
    for (text, secret) in [
        // Une lettre, ou « MAC », ou rien ne l'annonce.
        ("Ports 10-20-30-40-50-6a", "20"),
        ("VLAN 10 20 30 40 50 6a", "20"),
        ("VLAN 10 20 30 40 50 de", "20"),
        ("VLAN 12 23 95 ce 04 89 3f", "95"),
        ("Port 1 ab de 10 20 30 40", "20"),
        ("Port e4 47 53 61 62 92", "53"),
        ("Port x7e4 47 53 61 62 92", "53"),
        ("Ports ac-20-30-40-50-60", "30"),
        ("Port 1, MAC 10 20 30 40 50 60", "20"),
        ("MAC du port 10-20-30-40-50-60", "20"),
        ("Port : carte 10-20-30-40-50-60", "20"),
        ("10-20-30-40-50-60", "20"),
        ("FACE99-930894", "930894"),
        // Un autre signe, un zéro au début, du désordre.
        ("VLAN 10:20:30:40:50:60", "20"),
        ("VLAN 10.20.30.40.50.60", "20"),
        ("Port 00-50-56-12-34-56", "56"),
        ("Vlan 10 00-50-56-12-34-56", "56"),
        ("Port 52-54-00-12-34-56", "54"),
        ("Ports 05-02-03-04-01-06", "02"),
        // De quoi lire une adresse IP.
        ("VLAN-10-0-20-0", "20"),
        ("vlan-10-20-35-40", "35"),
        ("vlan-10-20-35-40-50", "35"),
    ] {
        for out in [veil(text), bare(text)] {
            assert!(!out.contains(secret), "{text} : {out}");
        }
    }
    // Une adresse IP connue l'emporte aussi sur la suite.
    let mut mask = Mask::new(&plan("", &[("SW", "10.20.30.40")]), ADDRESSES);
    assert!(!mask.text("VLAN 10-20-30-40").contains("20"));
}

/// Un numéro de quatre signes est aussi un débit : là, il reste.
#[test]
fn un_numero_court_ne_se_remplace_pas_dans_une_mesure() {
    for text in [
        "débit 1000 Mb/s",
        "1000 Mbit/s",
        "1000\u{a0}Mbps full duplex",
        "lien à 1000 b/s",
        "1000 BASE-T",
        "puissance 1000 W",
        "débit max = 1000",
        "débit : 1000",
        "Vitesse de 1000",
        "MTU 1000",
    ] {
        assert_eq!(numbered("1000", text).0, text);
    }
    for (text, wanted) in [
        ("série 1000", "série Numéro 1"),
        ("1000", "Numéro 1"),
        ("le 1000 a été changé", "le Numéro 1 a été changé"),
        ("1000 m'a lâché", "Numéro 1 m'a lâché"),
        ("1000 va en baie 3", "Numéro 1 va en baie 3"),
        ("débit du 1000 trop bas", "débit du Numéro 1 trop bas"),
        ("1000, débit 1000 Mb/s", "Numéro 1, débit 1000 Mb/s"),
        ("1000 - W2", "Numéro 1 - W2"),
        ("1000 S/N FCW12", "Numéro 1 S/N FCW12"),
        ("1000 M. X", "Numéro 1 M. X"),
        (
            "problème de débit, 1000 redémarré",
            "problème de débit, Numéro 1 redémarré",
        ),
        ("1000 to rack 3", "Numéro 1 to rack 3"),
    ] {
        assert_eq!(numbered("1000", text).0, wanted, "{text}");
    }
    // Un numéro qui a une lettre n'est pas une mesure, et un numéro de cinq signes ne reste jamais.
    assert_eq!(numbered("A7X4", "débit A7X4 Mb/s").0, "débit Numéro 1 Mb/s");
    for number in ["10000", "40000", "10-00", "A1000"] {
        let (out, _) = numbered(number, &format!("débit {number} Mb/s"));
        assert_eq!(out, "débit Numéro 1 Mb/s", "{number}");
    }
    // Ce qui reste s'annonce.
    assert_eq!(numbered("1000", "débit 1000 Mb/s").1, 1);
}

/// Un hasard qui se répète : la même graine donne les mêmes essais.
struct Dice(u64);

impl Dice {
    /// Un nombre plus petit que celui-ci.
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 33) as usize % most
    }

    fn one_of(&mut self, all: &[&'static str]) -> &'static str {
        all[self.below(all.len())]
    }
}

/// Ce qui se lit d'une valeur, quoi qui la sépare.
fn joined_low(text: &str) -> String {
    joined(&plain(text))
}

#[test]
fn au_hasard_aucune_adresse_materielle_ne_sort() {
    let mut dice = Dice(0x5eed_0001);
    for turn in 0..20_000 {
        // Une fois sur deux, une paire sans lettre : c'est là qu'une suite de nombres lui ressemble.
        let pair = |_| match dice.below(2) {
            0 => format!("{:02}", dice.below(100)),
            _ => format!("{:02x}", dice.below(256)),
        };
        let own: Vec<String> = (0..6).map(pair).collect();
        let is_number = |own: &String| own.bytes().all(|sign| sign.is_ascii_digit());
        // Des nombres qui montent sont une suite : voir `une_suite_de_vlan_ou_de_ports_reste`.
        if own.iter().all(is_number) && own.is_sorted() {
            continue;
        }
        let whole = own.concat();
        let quads: Vec<&str> = [0, 4, 8].map(|at| &whole[at..at + 4]).into();
        let halves = [&whole[..6], &whole[6..]];
        let card = match dice.below(8) {
            0 => own.join(":"),
            1 => own.join("-"),
            2 => own.join(" "),
            3 => own.join("."),
            4 => quads.join("."),
            5 => quads.join("-"),
            6 => halves.join("-"),
            _ => whole.clone(),
        };
        let card = if dice.below(2) == 0 {
            card.to_uppercase()
        } else {
            card
        };
        let before = [
            "",
            "carte ",
            "mac=",
            "SW-",
            "(",
            "port ",
            "VLAN 12 ",
            "Ports 1-2-3, ",
            "10.0.0.1 ",
        ];
        let before = dice.one_of(&before);
        let after = dice.one_of(&["", ".", ", eth0", ")", " VLAN 10 20 30 40 50 60", "-B"]);
        // D'un seul tenant ou en deux moitiés, des chiffres seuls ne se masquent que si le schéma les connaît.
        let has_letter = whole.bytes().any(|sign| sign.is_ascii_alphabetic());
        let has_digit = whole.bytes().any(|sign| sign.is_ascii_digit());
        // Pareil pour « face » et des chiffres.
        let mut rests = cards::WORDS.iter().filter_map(|word| whole.strip_prefix(word));
        let is_word = rests.any(|rest| rest.bytes().all(|sign| sign.is_ascii_digit()));
        let is_known = dice.below(2) == 0 || !has_letter || !has_digit || is_word;
        let document = noted("", if is_known { &card } else { "" });
        let text = format!("{before}{card}{after}");
        for veils in [false, true] {
            let mut mask = Mask::new(&document, ADDRESSES);
            mask.veils = veils;
            let out = joined_low(&mask.text(&text));
            for part in halves {
                assert!(!out.contains(part), "{turn} : {text} devient {out}");
            }
        }
    }
}

#[test]
fn au_hasard_aucun_numero_de_serie_de_cinq_signes_ne_sort() {
    const SIGNS: &[u8] = b"0123456789ABCDEFGHJKLMNPRSTUVWXYZ";
    let mut dice = Dice(0x5eed_0002);
    for turn in 0..20_000 {
        let kinds = if dice.below(3) == 0 { 10 } else { SIGNS.len() };
        let mut own: String = (0..5 + dice.below(8))
            .map(|_| char::from(SIGNS[dice.below(kinds)]))
            .collect();
        if !own.bytes().any(|sign| sign.is_ascii_digit()) {
            own.replace_range(..1, "7");
        }
        let shown = if dice.below(2) == 0 {
            own.to_lowercase()
        } else {
            own.clone()
        };
        let before = dice.one_of(&[
            "",
            "série ",
            "débit ",
            "débit : ",
            "MTU ",
            "S/N:",
            "(",
            "vitesse de ",
        ]);
        let after = dice.one_of(&[
            "",
            ".",
            " Mb/s",
            " Gbit/s",
            " m",
            " W",
            " BASE-T",
            ")",
            " et 1000 Mb/s",
        ]);
        let text = format!("{before}{shown}{after}");
        let (out, _) = numbered(&own, &text);
        assert_eq!(out, format!("{before}Numéro 1{after}"), "{turn} : {text}");
    }
}

#[test]
fn au_hasard_aucune_suite_de_vlan_ou_de_ports_ne_s_efface() {
    let mut dice = Dice(0x5eed_0003);
    for turn in 0..20_000 {
        let has_dashes = dice.below(2) == 0;
        let count = 2 + dice.below(11);
        // À tirets, quatre ou cinq nombres à distance inégale peuvent être une adresse IP.
        let step = if has_dashes && count < 6 {
            1
        } else {
            1 + dice.below(40)
        };
        let (mut at, mut own) = (1 + dice.below(60), Vec::new());
        for _ in 0..count {
            own.push(at);
            at += if step == 1 { 1 } else { 1 + dice.below(step) };
        }
        let has_zeros = dice.below(3) == 0;
        let own = own.iter().map(|own| {
            if has_zeros {
                format!("{own:02}")
            } else {
                own.to_string()
            }
        });
        let own: Vec<String> = own.collect();
        let mark = if has_dashes {
            "-"
        } else {
            dice.one_of(&[" ", ", ", "_"])
        };
        // Des traits de soulignement valent des tirets.
        if mark == "_" && (4..6).contains(&count) {
            continue;
        }
        let before = dice.one_of(&[
            "VLAN ",
            "Ports ",
            "vlans : ",
            "Port-",
            "VLAN autorisés ",
            "Trunk ",
        ]);
        let after = dice.one_of(&["", ".", " de la baie", ", voir le plan", ")"]);
        // « 10 20 30 40 50 de » aussi peut être une adresse : voir `une_suite_douteuse_se_masque`.
        let after = if count == 5 { "" } else { after };
        let text = format!("{before}{}{after}", own.join(mark));
        assert_eq!(veil(&text), text, "{turn}");
        let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
        assert_eq!(mask.text(&text), text, "{turn}");
        assert!(mask.left().is_empty(), "{turn} : {text}");
    }
}
