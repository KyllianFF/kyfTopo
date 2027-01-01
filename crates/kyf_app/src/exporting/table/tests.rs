use super::*;
use crate::exporting::{Format, Made, Sight, Subject, Wish, make};
use crate::session::Session;
use kyf_model::{DeviceDetails, ObjectId, Position, noted};

const NOTHING: Hidden = Hidden {
    names: false,
    addresses: false,
};

fn device(rank: usize, name: &str, details: DeviceDetails) -> Device {
    let mut own = Device::new(
        ObjectId::new(format!("d{rank}")),
        "switch",
        name,
        Position::default(),
    );
    own.address = Some(format!("10.0.99.{}/24", rank + 1));
    own.details = noted(details);
    own
}

fn listed(devices: Vec<Device>, hidden: Hidden, hides_numbers: bool) -> Made {
    let document = Document::new("Siège", devices, Vec::new()).unwrap();
    let subject = Subject {
        saving: Session::new(document).saving(),
        name: "Siège".to_owned(),
    };
    let wish = Wish {
        hides_numbers,
        ..Wish::new(Format::Csv, hidden)
    };
    make(&subject, wish, Sight::default(), &|| false).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Relit comme un tableur français : des points-virgules, et des guillemets qui protègent tout.
fn read(bytes: &[u8]) -> Vec<Vec<String>> {
    let text = std::str::from_utf8(bytes)
        .unwrap()
        .strip_prefix('\u{feff}')
        .unwrap();
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut signs = text.chars().peekable();
    let mut is_quoted = false;
    while let Some(sign) = signs.next() {
        match sign {
            '"' if is_quoted && signs.peek() == Some(&'"') => cell.extend(signs.next()),
            '"' => is_quoted = !is_quoted,
            ';' if !is_quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !is_quoted => {
                assert_eq!(signs.next(), Some('\n'));
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            sign => cell.push(sign),
        }
    }
    assert!(!is_quoted && row.is_empty() && cell.is_empty());
    rows
}

#[test]
fn une_ligne_par_equipement_sous_ses_titres() {
    let details = DeviceDetails {
        status: Status::Maintenance,
        criticality: Some(Criticality::Critical),
        vendor: "Marque d'essai".to_owned(),
        serial: "FCW2140L0AB".to_owned(),
        site: "Œuvre ; bât. 2".to_owned(),
        warranty: "31/12/2028".to_owned(),
        description: "dit « cœur »\nsur \"deux\" lignes".to_owned(),
        ..DeviceDetails::default()
    };
    let made = listed(
        vec![
            device(0, "SW-Étage", details),
            device(1, "SW-2", DeviceDetails::default()),
        ],
        NOTHING,
        false,
    );
    let rows = read(&made.bytes);
    assert_eq!(rows[0], HEAD);
    assert_eq!(rows.len(), 3);
    let kind = kyf_catalog::find("switch").unwrap().name;
    let start = [
        "SW-Étage",
        kind,
        "10.0.99.1/24",
        "En maintenance",
        "Marque d'essai",
        "",
        "FCW2140L0AB",
    ];
    assert_eq!(rows[1][..7], start);
    assert_eq!(rows[1][8], "Œuvre ; bât. 2");
    assert_eq!(
        rows[1][14..],
        [
            "Critique",
            "31/12/2028",
            "dit « cœur »\nsur \"deux\" lignes",
            "Page 1"
        ]
    );
    assert_eq!((rows[2][3].as_str(), rows[2][14].as_str()), ("En service", ""));
    assert_eq!((made.names, made.addresses, made.numbers), (2, 2, 1));
    assert_eq!(made.table.unwrap().rows.len(), 2);
}

/// Rien de ce que l'on écrit ne se calcule, et une valeur normale ne change pas.
#[test]
fn une_formule_reste_du_texte() {
    for bad in [
        "=1+1",
        "+cmd|' /C calc'!A0",
        "-2+3",
        "@SUM(A1)",
        "\t=1",
        "\r=1",
        " =1",
        "\u{a0}=1",
        "＝1+1",
        "-",
        "--1",
        "+A1",
        "\u{feff}=1",
        "=",
        "\n@x",
    ] {
        let own = cell(bad);
        let inner = own.trim_matches('"');
        let is_number = bad == "-";
        assert_eq!(inner.starts_with('\''), !is_number, "{bad:?} : {own}");
    }
    for good in [
        "-40",
        "+33 1 23 45 67 89",
        "-1,5",
        "SW-Core",
        "a=b",
        "10.0.0.1/24",
        "user@site",
        "1+1",
        "(-3)",
        "",
        "œ → «\u{a0}é\u{a0}»",
        "0012",
    ] {
        assert_eq!(cell(good).trim_matches('"'), good);
    }
    assert_eq!(cell("a\u{0}b\u{7}"), "ab");
    let evil = DeviceDetails {
        description: "=HYPERLINK(\"http://x.test\";\"ici\")".to_owned(),
        model: "-5+2;x".to_owned(),
        ..DeviceDetails::default()
    };
    let rows = read(&listed(vec![device(0, "@A1", evil)], NOTHING, false).bytes);
    for (column, start) in [(0, "'@"), (5, "'-"), (16, "'=")] {
        assert!(rows[1][column].starts_with(start), "{}", rows[1][column]);
    }
}

/// Un numéro masqué n'est ni dans sa colonne, ni dans une autre ; deux pareils ont le même remplaçant.
#[test]
fn les_numeros_ont_leur_masque() {
    let own = |serial: &str, tag: &str, text: &str| DeviceDetails {
        serial: serial.to_owned(),
        asset_tag: tag.to_owned(),
        description: text.to_owned(),
        ..DeviceDetails::default()
    };
    let devices = || {
        vec![
            device(
                0,
                "SW-1",
                own("FCW2140L0AB", "INV-7", "série fcw2140l0ab, puis FCW2140L0AB2"),
            ),
            device(1, "SW-2", own("FCW2140L0AB2", "", "")),
            device(2, "SW-3", own("fcw2140l0ab", "12", "12 ports, İNV-7")),
        ]
    };
    let made = listed(devices(), NOTHING, true);
    let text = String::from_utf8(made.bytes.to_vec()).unwrap().to_lowercase();
    assert!(!text.contains("fcw2140") && !text.contains("inv-7"), "{text}");
    let rows = read(&made.bytes);
    assert_eq!(rows[1][6], rows[3][6]);
    assert_eq!(rows[1][16], format!("série {}, puis {}", rows[1][6], rows[2][6]));
    assert_eq!(rows[2][7], "", "ce qui est vide le reste");
    assert!(
        rows[3][16].starts_with("12 ports"),
        "trop court pour se chercher ailleurs"
    );
    assert_eq!(made.numbers, 5);
    assert!(
        made.stays
            .contains("les descriptions, les lieux et le nom du fichier")
    );
    let shown = listed(devices(), NOTHING, false);
    assert!(
        String::from_utf8(shown.bytes.to_vec())
            .unwrap()
            .contains("FCW2140L0AB2")
    );
}

#[test]
fn les_noms_et_les_adresses_se_masquent_aussi() {
    let details = DeviceDetails {
        hostname: "srv-fennec".to_owned(),
        description: "remplace SW-Lyrane, 10.0.99.1".to_owned(),
        ..DeviceDetails::default()
    };
    let hidden = Hidden {
        names: true,
        addresses: true,
    };
    let made = listed(vec![device(0, "SW-Lyrane", details)], hidden, false);
    let text = String::from_utf8(made.bytes.to_vec()).unwrap().to_lowercase();
    for value in ["lyrane", "fennec", "10.0.99"] {
        assert!(!text.contains(value), "{value}");
    }
    assert_eq!((made.names, made.addresses), (1, 2));
    assert!(made.left.is_empty());
}

/// Des cellules tirées au hasard, toujours les mêmes : relues, elles disent ce que le tableau dit, et aucune ne se calcule.
#[test]
fn au_hasard_le_tableau_se_relit() {
    let signs: Vec<char> = "=+-@\t\r\n;\",' aé0→".chars().collect();
    let mut seed = 11_u64;
    let mut draw = |most: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % most
    };
    for _ in 0..3_000 {
        let text: String = (0..draw(9)).map(|_| signs[draw(signs.len())]).collect();
        let mut row = Row::default();
        row[3].clone_from(&text);
        let table = Table { rows: vec![row] };
        let rows = read(&table.bytes());
        assert_eq!((rows.len(), rows[1].len()), (2, HEAD.len()), "{text:?}");
        let own = &rows[1][3];
        let clean = text.replace("\r\n", "\n").replace('\r', "\n");
        assert_eq!(
            own.strip_prefix('\'').filter(|own| **own == clean).unwrap_or(own),
            clean
        );
        let first = own.trim_start().chars().next();
        let is_number = own
            .chars()
            .skip(1)
            .all(|sign| !sign.is_alphabetic() && !"=@\"';".contains(sign));
        assert!(
            !first.is_some_and(|first| "=@".contains(first)) || is_number && false,
            "{own:?}"
        );
    }
}
