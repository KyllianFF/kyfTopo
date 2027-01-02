//! Les adresses matérielles, les suites de nombres qui leur ressemblent, et les numéros de série courts.

use super::veil::VEIL;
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

/// La description d'un port se tape dans le tiroir : un nom ou une adresse n'en sort pas.
#[test]
fn la_description_d_un_port_se_masque() {
    let mut device = Device::new(ObjectId::new("o"), "switch", "SW-Quokka", Position::default());
    device.interfaces = vec![Interface::new(ObjectId::new("p"), "1")];
    let mut session = crate::session::Session::new(Document::new("", vec![device], Vec::new()).unwrap());
    let typed = crate::details::Field::PortDescription(ObjectId::new("p"));
    let command = typed.command(&ObjectId::new("o"), "vers sw-quokka, 10.77.12.9");
    session.play(&command.unwrap()).unwrap();
    let document = session.document();
    let masked = Mask::new(document, BOTH).document(document, &|| false).unwrap();
    let own = masked.devices()[0].interfaces[0].details.as_deref().unwrap();
    assert_eq!(own.description, "vers Équipement 1, Adresse 1");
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

/// Ce texte de plusieurs lignes, et ce qui s'y annonce encore.
fn note(text: &str) -> (String, usize) {
    let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
    let out = mask.lines(text, 10_000);
    (out, mask.left().len())
}

/// Un retour à la ligne la coupe comme une adresse IP : elle se masque, et les retours à la ligne demeurent.
#[test]
fn une_adresse_coupee_par_une_ligne_se_masque() {
    for (text, wanted) in [
        ("Carte\n3c:5a:b4:\n9f:e1:7d\nfin", "Carte\nAdresse 1\n\nfin"),
        ("3c:5a:b4\n9f:e1:7d", "Adresse 1\n"),
        ("3c:5a:b4\n:9f:e1:7d", "Adresse 1\n"),
        ("3C-5A-\n  B4-9F-E1-7D.", "Adresse 1\n."),
        ("3c 5a b4\n9f e1 7d", "Adresse 1\n"),
        ("3c5a.b49f.\ne17d", "Adresse 1\n"),
        ("3c5ab4-\n9fe17d", "Adresse 1\n"),
        ("3c5ab4\n9fe17d", "Adresse 1\n"),
        ("10-20-30-40-\n5a-6b", "Adresse 1\n"),
        ("50:06:01:60:3b:a0:\n12:34", "Adresse 1\n"),
        (
            "VLAN 12\n02:00:5e:10:00:01\n10 ports",
            "VLAN 12\nAdresse 1\n10 ports",
        ),
    ] {
        assert_eq!(note(text), (wanted.to_owned(), 0), "{text}");
    }
    for text in [
        "VLAN 10 20 30\n40 50 60",
        "Ports 01-02-03-\n04-05-06",
        "le 01-02-27\n10:20:30",
        "VLAN 10\n20 ports\n30 câbles",
    ] {
        assert_eq!(note(text), (text.to_owned(), 0));
    }
}

/// Rien que des chiffres, sans indice : coupée à côté de son signe, elle se lit comme d'un seul trait. Sinon, elle s'annonce.
#[test]
fn une_adresse_de_chiffres_coupee_ne_se_tait_pas() {
    for text in [
        "56:66:05:79:\n03:53",
        "56:66:05:79\n:03:53",
        "56:66:05:79 :\n  03:53",
        "56:\n66:05:\n79:03:53",
        "56:66:5:79:\n3:53",
        "56-66-05-79-\n03-53",
        "56-66-05-79\n-03-53",
        "56-66-05-\n01-02-27",
        "56.66.05.79.\n03.53",
        "56.66.15.79\n.13.53",
        "5666.0579.\n0353",
        "5666.0579\n.0353",
        "56-66-05-79-\n03-53-11-22",
    ] {
        assert_eq!(note(text).1, 0, "{text}");
        assert_eq!(note(text).0.replace('\n', ""), "Adresse 1", "{text}");
        assert_eq!(veil(text).replace('\n', ""), VEIL, "{text}");
    }
    for text in [
        "56:66:05:79\n03:53",
        "56-66-05-79\n03-53",
        "56-66-05\n01-02-27",
        // Deux heures, ou une adresse.
        "10:20:30:\n11:45:50",
        "56:66:05:79:\n03:53:12",
    ] {
        assert!(note(text).0 == text && note(text).1 > 0, "{text}");
        assert_eq!(veil(text).replace('\n', ""), VEIL, "{text}");
    }
    for text in [
        "12:30:\n14:15",
        "12:30\n14:15\n16:30",
        "12:30:\n14:15:\n16:30",
        "10:20:30\n11:45:50",
        "01-02-27-\n02-03-27",
        "VLAN 10-20-30-\n40-50-60",
        "VLAN :\n10-20-30-\n40-50-60",
        "VLAN 30-40-50-\n10-11-12",
        "VLAN 30-40-50\n10-11-12",
        "VLAN 1001-1002-\n1003",
        "Baies A1-A2-A3-\nB1-B2-B3",
        "2026-2027\n1200 ports",
        // Un groupe de quatre est le plus souvent un port, une année ou une taille.
        "NAT 8080:8080\n8443",
        "NAT 8080:8080:\n8443",
        "6500:1000\n9000 MTU",
        "2026-2027-\n2028",
        "5666.0579\n0353",
        "Port 12:\n24 ports",
    ] {
        assert_eq!((&*veil(text), note(text)), (text, (text.to_owned(), 0)));
    }
    assert_eq!(note("Port 12:\n56:66:05:79:03:53").0, "Port 12:\nAdresse 1");
    // La ligne d'avant ne cache pas celle-là.
    assert_eq!(
        note("VLAN 10-20\n07-13-35\n-02-32-69").0,
        "VLAN 10-20\nAdresse 1\n"
    );
    assert_eq!(note("24 ports\n05-51-87-\n45-74-97").0, "24 ports\nAdresse 1\n");
    for before in ["Port 12", "VLAN 10 20 30", "12:30", "à 12:30:45", "MTU 9000"] {
        for card in ["00:50:56:\n12:34:56", "56:66:05:\n79:03:53"] {
            let text = format!("{before}\n{card}");
            assert_eq!(note(&text), (format!("{before}\nAdresse 1\n"), 0), "{text}");
        }
        let text = format!("{before}\n10:20:30:\n11:45:50");
        assert!(note(&text).1 > 0 && !veil(&text).contains("11:45"), "{text}");
    }
    for text in [
        "10:20:30:40:\n50:60:70:8000",
        "2001:0db8:\n0353::1",
        "10:20:30:40:\n50:60:70:80",
    ] {
        assert_eq!(note(text), ("Adresse 1\n".to_owned(), 0), "{text}");
    }
}

/// Pareil pour une adresse IP, son préfixe ou son masque.
#[test]
fn une_adresse_ip_coupee_par_une_ligne_se_masque() {
    for (text, wanted) in [
        ("2001:db8:\n77::1", "Adresse 1\n"),
        ("2001:db8\n:77::1", "Adresse 1\n"),
        ("2001:db8:77::\n1", "Adresse 1\n"),
        ("vers 2001:db8:1:2:\n3:4:5:6/64, puis", "vers Adresse 1\n, puis"),
        ("2001:db8:77::1/\n64", "Adresse 1\n"),
        ("10.0.\n20.1", "Adresse 1\n"),
        ("10.0.20\n.1", "Adresse 1\n"),
        ("10.0.20.\n0/24", "Adresse 1\n"),
        ("10.0.20.0/\n24", "Adresse 1\n"),
        ("10.0.20.0\n/24", "Adresse 1\n"),
        ("10.0.20.0/255.255.\n255.0", "Adresse 1\n"),
        ("10.0.20.1-\n20", "Adresse 1\n"),
        // Son début se lit comme une date.
        ("10.12.19.0/24", "Adresse 1"),
        ("10.12.19.0/\n24", "Adresse 1\n"),
        ("10.12.\n19.7", "Adresse 1\n"),
        ("Passerelle 10.10.20.\n15", "Passerelle Adresse 1\n"),
        ("Passerelle 10.12.19.\n150", "Passerelle Adresse 1\n"),
        ("le 10.10.20.\n15", "le Adresse 1\n"),
        ("le 10.12.19.7", "le Adresse 1"),
        // Une carte juste avant : elle ne prend pas son premier nombre.
        ("3c 5a b4 9f e1 7d 10.77.14.9/24", "Adresse 1 Adresse 2"),
        ("3c 5a b4 9f e1 7d\n10.77.14.9/24", "Adresse 1\nAdresse 2"),
        ("3c:5a:b4 9f:e1:7d 10.77.14.9", "Adresse 1 Adresse 2"),
        ("3c5a b49f e17d 2001:db8::1", "Adresse 1 Adresse 2"),
        // Deux lignes, deux adresses.
        ("10.0.0.1\n10.0.0.2", "Adresse 1\nAdresse 2"),
        ("vlan 30.\n10.0.0.1", "vlan 30.\nAdresse 1"),
        ("Interface:\n2001:db8::1", "Interface:\nAdresse 1"),
        ("2001:db8:\n77::1:5", "Adresse 1\n"),
        ("2001:9026\n:1e59::4", "Adresse 1\n"),
        ("Port 443:\n2001:db8::1", "Port 443:\nAdresse 1"),
        ("à 12:30:\n2001:db8::1", "à 12:30:\nAdresse 1"),
        ("10.0.0.1\n24 ports", "Adresse 1\n24 ports"),
        ("2001:db8::1:\n10 ports", "Adresse 1:\n10 ports"),
    ] {
        assert_eq!(note(text), (wanted.to_owned(), 0), "{text}");
        let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
        mask.veils = true;
        let shown = mask.lines(text, 10_000);
        assert_eq!(
            shown,
            wanted.replace("Adresse 1", VEIL).replace("Adresse 2", VEIL),
            "{text}"
        );
    }
}

#[test]
fn des_separateurs_meles_ne_cachent_pas_une_adresse() {
    for card in [
        "3C:5A:B4 9F:E1:7D",
        "3c-5a-b4:9f:e1:7d",
        "3c:5a:b4 - 9f:e1:7d",
        "3c: 5a: b4: 9f: e1: 7d",
        "3c.5a.b4-9f_e1 7d",
        "3c5a.b49f-e17d",
        "3c5a b49f:e17d",
        "3c,5a,b4,9f,e1,7d",
        "00-50-56 12:34:56",
    ] {
        for (before, after) in [("", ""), ("carte ", "."), ("SW-", ", eth0"), ("(", ")")] {
            let text = format!("{before}{card}{after}");
            assert_eq!(veil(&text), format!("{before}{VEIL}{after}"), "{text}");
            assert_eq!(bare(&text), format!("{before}Adresse 1{after}"), "{text}");
        }
    }
    assert_eq!(note("Port 3 11 64:\n34 61 1d 29").0, "Port 3 Adresse 1\n");
    // Rien que des chiffres : un export l'annonce, une présentation l'efface.
    for (before, card) in [
        ("code ", "45-12-88 31-07-90"),
        ("VLAN 12, ", "40_37 48 75 - 10 41"),
        ("Port ", "12-34-56 78:90:12"),
    ] {
        let text = format!("{before}{card}");
        assert_eq!(note(&text), (text.clone(), 1));
        assert_eq!(veil(&text), format!("{before}{VEIL}"));
    }
}

/// Un mot proche, devant ou derrière, lève le doute.
#[test]
fn douze_chiffres_se_masquent_pres_d_un_indice() {
    for text in [
        "MAC de la carte : 345678901234",
        "Adresse MAC du port 3 du switch : 345678901234",
        "345678901234 (MAC)",
        "345678-901234 est la MAC du port",
        "Adresse physique 345678901234",
        "Adresse matérielle : 345678901234",
        "BSSID relevé hier : 345678901234",
        "MAC du port : face99930894",
    ] {
        for out in [veil(text), bare(text)] {
            assert!(
                !out.contains("901234") && !out.contains("930894"),
                "{text} : {out}"
            );
        }
    }
    assert_eq!(
        bare("BSSID relevé hier : 15-09-55 77-10-29"),
        "BSSID relevé hier : Adresse 1"
    );
    // L'indice est celui d'une autre adresse.
    let text = "Client 450122880012, MAC 3c:5a:b4:9f:e1:7d";
    assert_eq!(bare(text), "Client 450122880012, MAC Adresse 1");
}

/// Un indice ne désigne qu'une adresse, sur sa ligne : il ne dit rien de la ligne d'avant.
#[test]
fn un_indice_ne_sert_qu_une_fois() {
    let card = "3c:5a:b4:9f:e1:7d";
    for own in [
        "VLAN 10 20 30 40 50 60",
        "Ports 01-02-03-04-05-06",
        "Client 450122880012",
        "le 01-02-27 10:20:30",
        "Baies A1 A2 A3 B1 B2 B3",
    ] {
        for hint in ["MAC ", "MAC : ", "Adresse MAC ", "MAC du port ", "mac="] {
            for (text, wanted) in [
                (
                    format!("{own}\n{hint}{card}\nfin"),
                    format!("{own}\n{hint}Adresse 1\nfin"),
                ),
                (format!("{hint}{card}\n{own}"), format!("{hint}Adresse 1\n{own}")),
                (format!("{own}, {hint}{card}"), format!("{own}, {hint}Adresse 1")),
                (format!("{hint}{card}, {own}"), format!("{hint}Adresse 1, {own}")),
                (
                    format!("{own}\n{hint}3c:5a:b4:\n9f:e1:7d\n{own}"),
                    format!("{own}\n{hint}Adresse 1\n\n{own}"),
                ),
                (format!("{own}\nMAC inconnue"), format!("{own}\nMAC inconnue")),
            ] {
                assert_eq!(note(&text), (wanted.clone(), 0), "{text}");
                let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
                mask.veils = true;
                assert_eq!(
                    mask.lines(&text, 10_000),
                    wanted.replace("Adresse 1", VEIL),
                    "{text}"
                );
            }
        }
    }
}

/// Un indice ne vaut que pour sa ligne. La suivante se masque si elle a d'elle-même la forme d'une adresse.
#[test]
fn un_indice_ne_passe_pas_a_la_ligne() {
    for hint in ["Filtrage MAC", "Filtrage MAC :", "Adresse MAC", "BSSID", "Carte"] {
        for own in [
            "VLAN 10 20 30 40 50 60",
            "Ports 01-02-03-04-05-06",
            "Client 450122880012",
            "Relevé le 01-02-27 10:20:30",
            "10 20 30 40 50 60",
        ] {
            let text = format!("{hint}\n{own}");
            assert_eq!((note(&text), veil(&text)), ((text.clone(), 0), text));
        }
        let text = format!("{hint}\n3c:5a:b4:9f:e1:7d");
        assert_eq!(note(&text), (format!("{hint}\nAdresse 1"), 0));
    }
    // Douze chiffres au début de cette ligne sont un doute : il se dit.
    let text = "MAC :\n345678901234";
    assert_eq!(
        (note(text), veil(text)),
        ((text.to_owned(), 1), format!("MAC :\n{VEIL}"))
    );
}

/// Une suite protégée finit avec sa ligne : ce qui la suit se lit seul.
#[test]
fn une_suite_ne_protege_pas_la_ligne_d_apres() {
    for own in [
        "Ports 01-02-03-04-05-06",
        "VLAN 10 20 30 40 50 60",
        "Baies A1 A2 A3 B1 B2 B3",
    ] {
        for (next, wanted) in [
            ("10.51.92.\n6", "Adresse 1\n"),
            ("10.51.92.6", "Adresse 1"),
            ("10.51.\n92.6/24", "Adresse 1\n"),
            ("70:71:72:73:74:75", "Adresse 1"),
            ("3c:5a:b4:\n9f:e1:7d", "Adresse 1\n"),
            ("10.51.92 à voir", "10.51.92 à voir"),
        ] {
            let text = format!("{own}\n{next}");
            let (shown, count) = note(&text);
            assert_eq!(shown, format!("{own}\n{wanted}"));
            assert_eq!(count, usize::from(next == wanted), "{text}");
        }
    }
}

/// Ce qui reste d'une adresse s'annonce dans un export, et s'efface d'une présentation.
#[test]
fn un_morceau_d_adresse_s_annonce() {
    for (text, piece) in [
        ("cartes en 3c:5a:b4", "3c:5a:b4"),
        ("finit par 9f:e1:7d.", "9f:e1:7d"),
        ("3c-5a-b4-9f-e1 illisible", "3c-5a-b4-9f-e1"),
        ("3c 5a b4 9f e1 illisible", "3c 5a b4 9f e1"),
        ("3c5a.b49f illisible", "3c5a.b49f"),
        ("MAC en 3c5ab4", "3c5ab4"),
        ("MAC finit par 7d-11", "7d-11"),
    ] {
        let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
        assert_eq!(mask.text(text), text);
        let left: Vec<String> = mask.left().into_iter().map(|left| left.text).collect();
        assert_eq!(left, [piece], "{text}");
        assert_eq!(veil(text), text.replace(piece, VEIL));
    }
}

/// « 7.2.4.1 » coupé par un retour à la ligne est plutôt une version : il reste et se dit. Une présentation ne peut rien dire : elle l'efface.
#[test]
fn une_version_coupee_par_une_ligne_s_annonce() {
    let text = "Firmware 7.2.\n4.1";
    assert_eq!(
        (note(text), veil(text)),
        ((text.to_owned(), 1), format!("Firmware {VEIL}\n"))
    );
    assert_eq!(note("Firmware 7.2\n4.1 ports").1, 0);
}

/// Des baies, des dates et des heures ressemblent à une adresse, et restent.
#[test]
fn une_suite_de_baies_ou_de_dates_reste() {
    for text in [
        "Rack 01-02-03-04-05-06",
        "Racks 10 20 30 40 50 60",
        "Baies A1-A2-A3-B1-B2-B3",
        "Baies A1 A2 A3 B1 B2 B3 C1 C2",
        "Salles B1-B2-B3-B4",
        "VLAN 10-20 30-40 50-60",
        "VLAN 10 - 20 - 30 - 40 - 50 - 60",
        "VLAN 10-20-30 11-12-13",
        "VLAN 10 20 30 de la baie",
        "Ports 1:1 1:2 1:3",
        "le 01-02-27 10:20:30",
        "31.12.26 23:59:59",
        "du 01-02-27 03-02-27",
        "27-02-01 10:20:30",
        "ouvert 10:20-11:30 12:40-13:50",
        "2027-01-02 10:20:30.45",
        "Salle B1-A2-C3",
        "MAC relevée le 01-02-27",
        "MAC relevée le 01-02-27 10:20:30",
        "VLAN 10 20 30 40 50 60, filtrage MAC actif",
    ] {
        assert_eq!((&*veil(text), note(text)), (text, (text.to_owned(), 0)));
    }
}

/// Un numéro écrit comme une date ne se remplace pas : il s'annonce, même avec des barres.
#[test]
fn un_numero_de_serie_ecrit_comme_une_date_s_annonce() {
    for number in ["01/02/27", "01-02-27", "2027/01"] {
        let text = format!("posé le {number}");
        assert_eq!(numbered(number, &text), (text, 1));
    }
    assert_eq!(numbered("01/02/27", "posé le 03/02/27").1, 0);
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

/// Coupée par une ligne, aux séparateurs mêlés, ou rien que des chiffres près d'un indice : elle ne sort pas, et un export qui en laisse
/// un doute l'annonce.
#[test]
fn au_hasard_aucune_adresse_coupee_ou_melee_ne_sort() {
    const MARKS: [&str; 14] = [
        ":", "-", ".", "_", " ", ":\n", "-\n", ".\n", "\n", "\n:", ": ", " - ", "\n  ", "-",
    ];
    let mut dice = Dice(0x5eed_0004);
    for turn in 0..10_000 {
        let kind = dice.below(4);
        let pair = |_| match dice.below(2) {
            0 => format!("{:02}", dice.below(100)),
            _ => format!("{:02x}", dice.below(256)),
        };
        let own: Vec<String> = (0..6).map(pair).collect();
        // Un « de » entre des nombres est un mot.
        let is_plain =
            |own: &String| own.bytes().all(|sign| sign.is_ascii_digit()) || broken::SMALL.contains(&&**own);
        let is_number = own.iter().all(is_plain);
        let whole = own.concat();
        let halves = [&whole[..6], &whole[6..]];
        let (size, is_hinted) = match kind {
            0 | 1 => (2, dice.below(2) == 0),
            2 => (4, dice.below(2) == 0),
            _ => (6, true),
        };
        // Un même signe partout, et un autre à un endroit ou deux.
        let usual = dice.one_of(&[":", "-", ".", " "]);
        let count = 12 / size;
        let other = [1 + dice.below(count - 1), 1 + dice.below(count - 1)];
        let mut card = String::new();
        for rank in 0..count {
            if other.contains(&rank) {
                card.push_str(dice.one_of(&MARKS));
            } else if rank > 0 {
                card.push_str(usual);
            }
            card.push_str(&whole[rank * size..(rank + 1) * size]);
        }
        if kind == 3 && dice.below(2) == 0 {
            card.clone_from(&whole);
        }
        if dice.below(2) == 0 {
            card = card.to_uppercase();
        }
        let plain = ["", "carte ", "SW-", "(", "voir\n", "VLAN 12, ", "10.0.0.1, "];
        let before = [
            "MAC ",
            "MAC de la carte : ",
            "adresse MAC du port 3 : ",
            "BSSID relevé hier : ",
            "mac=",
        ];
        let after = [" (MAC)", " est la MAC du port", ", adresse MAC"];
        let (before, after) = match (is_hinted, dice.below(2)) {
            (true, 0) => (dice.one_of(&before), dice.one_of(&["", ".", "\nfin", ")"])),
            (true, _) => (dice.one_of(&["", "voir ", "(", "client "]), dice.one_of(&after)),
            _ => (
                dice.one_of(&plain),
                dice.one_of(&["", ".", ", eth0", "\nfin", ")"]),
            ),
        };
        let text = format!("{before}{card}{after}");
        // En groupes de quatre, ce peut être un mot : sans lettre ni chiffre, sans indice, rien ne le dit.
        let is_word = !whole.bytes().any(|sign| sign.is_ascii_digit());
        let words = ["cafe", "face"].iter().any(|word| whole.starts_with(word));
        if !is_hinted && (size == 4 && (is_number || is_word || words)) {
            continue;
        }
        for veils in [false, true] {
            let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
            mask.veils = veils;
            let shown = mask.lines(&text, 10_000);
            let out = joined_low(&shown);
            let is_out = halves.iter().any(|part| out.contains(part));
            let is_told = !veils && !is_hinted && is_number && !mask.left().is_empty();
            // Sans lettre ni indice, une suite qui se lit comme des dates, ou que « VLAN » annonce, reste.
            let groups = broken::Groups::read(&folded(&card).0, 0, 2);
            let signs = folded(&card).0;
            let has_list = || {
                let lines = groups.lines(&signs);
                lines.iter().any(|own| own.len() > 2 && own.go_up(&signs))
            };
            let is_list = before.starts_with("VLAN")
                && (groups.go_up(&signs) || groups.are_lists(&signs) || has_list());
            let has_date =
                groups.are_dates(&signs) || groups.lines(&signs).iter().any(|own| own.are_dates(&signs));
            let is_date = is_number && !is_hinted && (has_date || is_list);
            assert!(
                !is_out || is_told || is_date,
                "{turn} : {text:?} devient {shown:?}"
            );
        }
    }
}

/// L'inverse : des VLAN, des ports, des baies, des dates et des heures, mêlés, restent tels quels et ne s'annoncent pas. Seules les dates et
/// les heures passent à la ligne : une suite finit avec la sienne.
#[test]
fn au_hasard_aucune_suite_coupee_ni_aucune_date_ne_s_efface() {
    let mut dice = Dice(0x5eed_0005);
    for turn in 0..10_000 {
        let count = 6 + dice.below(5);
        let list = [
            "VLAN ", "Ports ", "Rack ", "Baies : ", "Salles ", "Câbles ", "Slots ",
        ];
        let (before, own, marks): (_, Vec<String>, &[&'static str]) = match dice.below(4) {
            0 => {
                let mut at = 1 + dice.below(20);
                let own = (0..count).map(|_| {
                    at += 1 + dice.below(7);
                    format!("{at:02}")
                });
                let own = own.collect();
                (dice.one_of(&list), own, &["-", " ", " - ", "_"])
            }
            1 => {
                let mut at = dice.below(6);
                let own = (0..count).map(|_| {
                    at += 1 + dice.below(4);
                    format!("{}{}", char::from(b'A' + (at / 10) as u8), at % 10)
                });
                let own = own.collect();
                (
                    dice.one_of(&["Baies ", "Racks ", "Salles : ", "Prises "]),
                    own,
                    &["-", " ", "_"],
                )
            }
            2 => {
                let mark = dice.one_of(&["-", ".", "/"]);
                let date = format!(
                    "{:02}{mark}{:02}{mark}{:02}",
                    1 + dice.below(31),
                    1 + dice.below(12),
                    20 + dice.below(12)
                );
                let time = |dice: &mut Dice| {
                    format!(
                        "{:02}:{:02}:{:02}",
                        dice.below(24),
                        dice.below(60),
                        dice.below(60)
                    )
                };
                let own = [date, time(&mut dice), time(&mut dice)];
                let own = own[..2 + dice.below(2)].to_vec();
                (
                    dice.one_of(&["le ", "", "Relevé du ", "Sauvegarde "]),
                    own,
                    &[" ", "\n", " - "],
                )
            }
            _ => {
                let hour = |_| format!("{:02}:{:02}", dice.below(24), dice.below(60));
                let own = (0..count).map(hour).collect();
                (dice.one_of(&["ouvert ", "", "Ports "]), own, &["-", " ", "\n"])
            }
        };
        let usual = dice.one_of(marks);
        let other = 1 + dice.below(own.len() - 1);
        let mut text = before.to_owned();
        for (rank, own) in own.iter().enumerate() {
            if rank > 0 {
                text.push_str(if rank == other { dice.one_of(marks) } else { usual });
            }
            text.push_str(own);
        }
        text.push_str(dice.one_of(&["", ".", ", voir le plan", "\nfin"]));
        assert_eq!(note(&text), (text.clone(), 0), "{turn}");
        let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
        mask.veils = true;
        assert_eq!(mask.lines(&text, 10_000), text, "{turn}");
    }
}

/// Une note entière, dans les deux sens : ce qui est ordinaire reste au signe près, aucune adresse ne sort, et chaque ligne garde sa place.
#[test]
fn au_hasard_une_note_melee_ne_perd_que_ses_adresses() {
    let mut dice = Dice(0x5eed_0006);
    for turn in 0..10_000 {
        // Chaque ligne, et ce qui ne doit pas en sortir. Rien : elle ne change pas.
        let mut lines: Vec<(String, Vec<String>)> = Vec::new();
        for _ in 0..2 + dice.below(4) {
            let mark = dice.one_of(&[" ", "-", ", "]);
            let mut at = 1 + dice.below(20);
            let list: Vec<String> = (0..6 + dice.below(4))
                .map(|_| {
                    at += 1 + dice.below(7);
                    format!("{at:02}")
                })
                .collect();
            let list = list.join(mark);
            let digits: String = (0..12).map(|_| char::from(b'1' + dice.below(9) as u8)).collect();
            let (day, hour) = (1 + dice.below(28), dice.below(24));
            match dice.below(12) {
                0 => lines.push((format!("VLAN {list}"), vec![])),
                1 => lines.push((format!("Ports {list} du switch"), vec![])),
                2 => lines.push((format!("Client {digits}"), vec![])),
                3 => lines.push((format!("Relevé le {day:02}-01-27 {hour:02}:20:30"), vec![])),
                4 if dice.below(2) == 0 => {
                    let words = ["Filtrage MAC", "Filtrage MAC :", "Carte", "Adresse MAC"];
                    lines.push((dice.one_of(&words).to_owned(), vec![]));
                }
                4 => lines.push((
                    dice.one_of(&["Baies A1 A2 B1 B2 C1 C2", "", "RAS", "24 ports"])
                        .to_owned(),
                    vec![],
                )),
                5 => {
                    let (one, two) = (1 + dice.below(200), 1 + dice.below(200));
                    let (own, cut) = match dice.below(5) {
                        3 => (format!("10.{one}.{two}."), "6".to_owned()),
                        4 => (format!("2001:9{one:03}"), format!(":1{two:03}::7")),
                        0 => (format!("10.{one}."), format!("{two}.7/24")),
                        1 => (format!("10.{one}.{two}.0/"), "24".to_owned()),
                        _ => (format!("2001:db8:{one}:"), format!("{two}::7")),
                    };
                    let (first, last) = (own.trim_end_matches(['.', ':', '/']).to_owned(), cut.clone());
                    lines.push((own, vec![first]));
                    lines.push((cut, vec![last]));
                }
                _ => {
                    let is_number = dice.below(4) == 0;
                    let signs: &[u8] = if is_number {
                        b"123456789"
                    } else {
                        b"0123456789abcdef"
                    };
                    let pair = |dice: &mut Dice| {
                        let own = [(); 2].map(|()| char::from(signs[dice.below(signs.len())]));
                        String::from_iter(own)
                    };
                    let mut pairs: Vec<String> = (0..6).map(|_| pair(&mut dice)).collect();
                    if !is_number {
                        pairs[dice.below(3)] = "c7".to_owned();
                        pairs[3 + dice.below(3)] = "5e".to_owned();
                    }
                    let mark = dice.one_of(&[":", "-", " ", "."]);
                    let hint = ["MAC ", "Adresse MAC : ", "BSSID=", "MAC de la carte "];
                    let hint = if is_number || dice.below(2) == 0 {
                        dice.one_of(&hint)
                    } else {
                        ""
                    };
                    let (first, last) = (pairs[..3].join(mark), pairs[3..].join(mark));
                    let secrets = (vec![first.clone()], vec![last.clone()]);
                    match dice.below(4) {
                        0 => {
                            lines.push((format!("{hint}{first}{mark}").trim_end().to_owned(), secrets.0));
                            lines.push((last, secrets.1));
                        }
                        1 if !hint.is_empty() && !is_number => {
                            lines.push((hint.trim_end().to_owned(), vec![]));
                            lines.push((format!("{first}{mark}{last}"), vec![first, last]));
                        }
                        2 if !hint.is_empty() => {
                            lines.push((format!("{first}{mark}{last} (MAC)"), vec![first, last]));
                        }
                        _ => lines.push((format!("{hint}{first}{mark}{last}"), vec![first, last])),
                    }
                }
            }
        }
        let text: Vec<&str> = lines.iter().map(|(line, _)| &**line).collect();
        let text = text.join("\n");
        for veils in [false, true] {
            let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
            mask.veils = veils;
            let shown = mask.lines(&text, 10_000);
            let told = format!("{turn} : {text:?} devient {shown:?}");
            assert_eq!(shown.split('\n').count(), lines.len(), "{told}");
            for ((line, secrets), own) in lines.iter().zip(shown.split('\n')) {
                if secrets.is_empty() {
                    assert_eq!(line, own, "{told}");
                }
                assert!(!secrets.iter().any(|secret| own.contains(&**secret)), "{told}");
            }
            assert!(mask.left().is_empty(), "{told}");
        }
    }
}

/// Une adresse matérielle qui n'a que des chiffres, sans indice, coupée à chaque signe : rien n'en reste lisible sans avis. Une adresse
/// IPv6 reste une seule adresse, et une suite de VLAN ou des heures restent entières.
#[test]
fn au_hasard_aucune_adresse_de_chiffres_coupee_ne_se_tait() {
    let mut dice = Dice(0x5eed_0008);
    for turn in 0..2_000 {
        let size = [2, 2, 4][dice.below(3)];
        let mark = if size == 4 {
            "."
        } else {
            dice.one_of(&[":", "-", "."])
        };
        let signs: String = (0..12).map(|_| char::from(b'0' + dice.below(10) as u8)).collect();
        let own: Vec<&str> = (0..12 / size)
            .map(|at| &signs[at * size..(at + 1) * size])
            .collect();
        let cuts = [1 + dice.below(own.len() - 1), 1 + dice.below(own.len() - 1)];
        let mut card = own[0].to_owned();
        for (rank, own) in own.iter().enumerate().skip(1) {
            let is_cut = cuts[..1 + turn % 2].contains(&rank);
            match dice.below(2) {
                0 if is_cut => card.push_str(&format!("\n{mark}{own}")),
                _ if is_cut => card.push_str(&format!("{mark}\n{own}")),
                _ => card.push_str(&format!("{mark}{own}")),
            }
        }
        let plain = [
            "Port 12",
            "Poste 3-4",
            "NAT 8080:8080",
            "8443",
            "6500:1000",
            "9000 MTU",
            "MTU 1500",
            "12:30",
            "ouvert 08:30-12:15",
            "à 12:30:45",
            "VLAN 10 20 30",
            "VLAN 10-20",
            "VLAN 12",
            "24 ports",
        ];
        let line = dice.one_of(&plain);
        let before = [
            String::new(),
            "voir ".into(),
            "(".into(),
            "poste 3, ".into(),
            format!("{line}\n"),
        ];
        let before = &before[dice.below(5)];
        let line = dice.one_of(&plain);
        let end = [
            "".into(),
            ".".into(),
            ")".into(),
            " ok".into(),
            format!("\n{line}"),
        ];
        let end = &end[dice.below(5)];
        let text = format!("{before}{card}{end}");
        let groups = broken::Groups::read(&folded(&card).0, 0, 2);
        let signs = folded(&card).0;
        let lines = groups.lines(&signs);
        // Une colonne d'heures reste, même quand deux-points finissent ses lignes.
        let are_times = lines.len() > 2 && lines.iter().all(|own| own.are_dates(&signs));
        let is_date = size == 2 && (groups.are_dates(&signs) || are_times);
        for veils in [false, true] {
            let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
            mask.veils = veils;
            let shown = mask.lines(&text, 10_000);
            let is_told = !veils && !mask.left().is_empty();
            let has_all = card
                .split('\n')
                .any(|part| part.len() > 4 && shown.contains(part));
            assert!(
                !has_all || is_told || is_date,
                "{turn} : {text:?} devient {shown:?}"
            );
            assert_eq!(
                shown.matches('\n').count(),
                text.matches('\n').count(),
                "{text:?}"
            );
        }

        // Dans l'autre sens.
        let mut at = dice.below(20);
        let list = (0..6 + dice.below(9)).map(|_| {
            at += 1 + dice.below(9);
            format!("{at:02}")
        });
        let list: Vec<String> = list.collect();
        // Quatre nombres à tirets d'une même ligne peuvent être une adresse IP.
        let lines: Vec<String> = list.chunks(2 + dice.below(2)).map(|own| own.join("-")).collect();
        let list = format!("VLAN {}", lines.join("-\n"));
        let mut hour = || format!("{:02}:{:02}", dice.below(24), dice.below(60));
        let hours = [
            format!("{}:\n{}", hour(), hour()),
            format!("{}\n{}\n{}", hour(), hour(), hour()),
        ];
        let lines: Vec<&str> = (0..2 + dice.below(5)).map(|_| dice.one_of(&plain)).collect();
        for text in [&list, &hours[0], &hours[1], &lines.join("\n")] {
            assert_eq!(
                (veil(text), note(text)),
                (text.clone(), (text.clone(), 0)),
                "{turn}"
            );
        }
        let mut six: Vec<String> = (0..8).map(|_| format!("{}", 10 + dice.below(90))).collect();
        six[0].insert_str(0, "20");
        let cut = 3 + dice.below(4);
        let six = format!("{}:\n{}", six[..cut].join(":"), six[cut..].join(":"));
        assert_eq!(note(&six), ("Adresse 1\n".to_owned(), 0), "{turn} : {six:?}");
    }
}

/// Une adresse IP coupée à chaque endroit, même au milieu d'un nombre : rien n'en reste lisible sans avis.
#[test]
fn au_hasard_aucune_adresse_ip_coupee_ne_se_tait() {
    let mut dice = Dice(0x5eed_0007);
    for turn in 0..50 {
        let small = |dice: &mut Dice| [10, 11, 12, 20, 1][dice.below(5)];
        let card = match dice.below(4) {
            0 => format!("10.{}.{}.{}", dice.below(256), dice.below(256), dice.below(256)),
            1 => format!(
                "{}.{}.{}.{}",
                1 + dice.below(223),
                dice.below(256),
                dice.below(256),
                dice.below(256)
            ),
            // Ce qui se lit aussi comme une date ou une suite.
            2 => format!(
                "10.{}.{}.{}",
                small(&mut dice),
                small(&mut dice),
                10 + dice.below(90)
            ),
            _ => {
                let mut word = || format!("{:x}", 1 + dice.below(0xffff));
                let (one, two, three) = (word(), word(), word());
                match dice.below(3) {
                    0 => format!("2001:db8:{one}:{two}::{three}"),
                    1 => format!("fd00:{one}::{two}"),
                    _ => format!("fe80::{one}:{two}:{three}:1"),
                }
            }
        };
        let end = ["", "/24", " ok", ".", "\nfin", ")"][dice.below(6)];
        for before in [
            "",
            "Passerelle ",
            "MAC ",
            "VLAN 12, ",
            "Ports 1-2\n",
            "le ",
            "(",
            "adresse : ",
        ] {
            for cut in 1..card.len() {
                let (one, two) = card.split_at(cut);
                let text = format!("{before}{one}\n{two}{end}");
                for veils in [false, true] {
                    let mut mask = Mask::new(&plan("", &[]), ADDRESSES);
                    mask.veils = veils;
                    let shown = mask.lines(&text, 10_000);
                    // Un bout de moins de deux séparateurs ne dit presque rien.
                    let says = |part: &str| part.matches(['.', ':']).count() > 1 && shown.contains(part);
                    let is_told = !veils && !mask.left().is_empty();
                    assert!(
                        is_told || !says(one) && !says(two),
                        "{turn} : {text:?} devient {shown:?}"
                    );
                    assert_eq!(
                        shown.matches('\n').count(),
                        text.matches('\n').count(),
                        "{text:?}"
                    );
                }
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
