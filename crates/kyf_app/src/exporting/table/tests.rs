use super::*;
use crate::exporting::{Format, Made, Sight, Subject, Wish, make};
use crate::session::Session;
use kyf_model::{Criticality, DeviceDetails, ObjectId, Position, Status, noted};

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

/// La dernière colonne dit toutes les pages d'un équipement, dans leur ordre. Une page sans nom a son rang ; un nom de page masque ce
/// qu'il cite.
#[test]
fn un_equipement_dit_toutes_ses_pages() {
    let pages = [("p0", "Vue d'ensemble"), ("p1", "Étage de SW-Core"), ("p2", " ")];
    let pages = pages.map(|(own, name)| kyf_model::Page {
        id: ObjectId::new(own),
        name: name.to_owned(),
    });
    let on = |page: &str| kyf_model::Presence {
        page: ObjectId::new(page),
        position: Position { x: 0.0, y: 300.0 },
    };
    let mut devices = ["SW-Core", "SW-Etage", "SRV-Seul"]
        .iter()
        .enumerate()
        .map(|(rank, name)| device(rank, name, DeviceDetails::default()))
        .collect::<Vec<_>>();
    // Dans le fichier, ses pages viennent dans un autre ordre.
    (devices[0].page, devices[0].elsewhere) = (Some(ObjectId::new("p1")), vec![on("p2"), on("p0")]);
    devices[1].page = Some(ObjectId::new("p1"));
    let document = Document::paged("Siège", pages.into(), devices, Vec::new()).unwrap();
    let mut session = Session::new(document);
    for page in 0..3 {
        // D'où que l'on exporte, le tableau a tout le schéma.
        session.go_to_page(page);
        for (hidden, name) in [(NOTHING, "Étage de SW-Core"), (NAMES, "Étage de Équipement 1")] {
            let subject = Subject {
                saving: session.saving(),
                name: "Siège".to_owned(),
            };
            let made = make(
                &subject,
                Wish::new(Format::Csv, hidden),
                Sight::default(),
                &|| false,
            )
            .unwrap_or_else(|why| panic!("{why:?}"));
            let rows = read(&made.bytes);
            assert_eq!(rows.len(), 4);
            let last: Vec<&str> = rows.iter().map(|row| row.last().unwrap().as_str()).collect();
            let first = format!("Vue d'ensemble, {name}, Page 3");
            assert_eq!(last, ["Pages", &first, name, "Vue d'ensemble"]);
        }
    }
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
    assert_eq!(
        made.stays,
        "Restent lisibles\u{a0}: le nom du fichier, les noms d'équipements, les descriptions et les adresses."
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
        let table = Table {
            head: &HEAD,
            rows: vec![row.into()],
        };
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

const NAMES: Hidden = Hidden {
    names: true,
    addresses: false,
};

fn numbered(serial: &str, tag: &str, description: &str) -> DeviceDetails {
    DeviceDetails {
        serial: serial.to_owned(),
        asset_tag: tag.to_owned(),
        description: description.to_owned(),
        ..DeviceDetails::default()
    }
}

/// Un numéro ne se cherche que dans les descriptions, entier : ni une date, ni un modèle, ni un statut, ni un nom ne changent.
#[test]
fn un_numero_masque_ne_touche_que_des_mots_entiers() {
    let mut own = numbered(
        "2028",
        "1000",
        "garantie du 31/12/2028, 1000 postes, ISR1000, 2028-01-15, 10.0.1000",
    );
    own.warranty = "31/12/2028".to_owned();
    own.model = "ISR1000".to_owned();
    own.room = "1000".to_owned();
    let status = numbered("En service", "aucun", "aucun défaut");
    let made = listed(
        vec![device(0, "SW-1000", own), device(1, "SW-aucune", status)],
        NOTHING,
        true,
    );
    let rows = read(&made.bytes);
    assert_eq!((&*rows[1][0], &*rows[2][0]), ("SW-1000", "SW-aucune"));
    assert_eq!(
        (&*rows[1][5], &*rows[1][9], &*rows[1][15]),
        ("ISR1000", "1000", "31/12/2028")
    );
    assert_eq!((&*rows[2][3], &*rows[2][16]), ("En service", "aucun défaut"));
    let tag = &rows[1][7];
    assert_eq!(
        rows[1][16],
        format!("garantie du 31/12/2028, {tag} postes, ISR1000, 2028-01-15, 10.0.1000")
    );
    let left: Vec<&str> = made.left.iter().map(|one| &*one.text).collect();
    assert!(
        left.contains(&"1000"),
        "il se lit encore dans le nom et la salle : {left:?}"
    );
}

/// Un numéro qui est aussi un nom : un seul remplaçant, et le même partout où ce texte se lit.
#[test]
fn un_numero_egal_a_un_nom_n_a_qu_un_remplacant() {
    let devices = || {
        vec![
            device(
                0,
                "PC-0001",
                numbered("PC-0003", "PC 0003", "jumeau de PC-0003 et de pc0003"),
            ),
            device(1, "PC-0003", numbered("X1Y2Z3", "", "")),
        ]
    };
    let rows = read(&listed(devices(), NAMES, true).bytes);
    assert_eq!((&*rows[1][0], &*rows[2][0]), ("Équipement 1", "Équipement 2"));
    assert_eq!((&*rows[1][6], &*rows[1][7]), ("Équipement 2", "Équipement 2"));
    assert_eq!(rows[1][16], "jumeau de Équipement 2 et de Équipement 2");
    assert_eq!(rows[2][6], "Numéro 1");
    // Le nom reste montré : il ne change pas, et l'avis le dit.
    let made = listed(devices(), NOTHING, true);
    let rows = read(&made.bytes);
    assert_eq!((&*rows[1][0], &*rows[2][0]), ("PC-0001", "PC-0003"));
    assert_eq!(rows[1][16], format!("jumeau de {0} et de {0}", rows[1][6]));
    assert!(made.left.iter().any(|one| one.text == "PC-0003"));
}

/// Le même numéro sans ses tirets se remplace aussi ; pris dans un mot plus long, court ou dans un lieu, il s'annonce.
#[test]
fn un_numero_ecrit_autrement_ne_passe_pas_en_silence() {
    let text = "série FCW2140L0AB, FCW 2140 L0AB, inv A7X, lot FCW2140L0AB9";
    let mut own = numbered("FCW-2140-L0AB", "A7X", text);
    own.rack = "fcw2140l0ab".to_owned();
    own.members = vec![kyf_model::Member {
        name: "M1".to_owned(),
        model: String::new(),
        serial: "ZZT7788Q".to_owned(),
    }];
    let other = numbered("", "", "remplace ZZT7788Q");
    let made = listed(
        vec![device(0, "SW-1", own), device(1, "SW-2", other)],
        NOTHING,
        true,
    );
    let rows = read(&made.bytes);
    let serial = &rows[1][6];
    assert_eq!(
        rows[1][16],
        format!("série {serial}, {serial}, inv A7X, lot FCW2140L0AB9")
    );
    assert!(!rows[2][16].contains("ZZT"), "celui d'un membre de pile aussi");
    let left: Vec<&str> = made.left.iter().map(|one| &*one.text).collect();
    for wanted in ["A7X", "FCW2140L0AB", "fcw2140l0ab"] {
        let is_told = left.iter().any(|one| one.eq_ignore_ascii_case(wanted));
        assert!(is_told, "{wanted} : {left:?}");
    }
}

/// Masquer les numéros de huit fois plus d'équipements prend à peu près huit fois plus de temps, pas soixante-quatre : tout ne se relit
/// pas pour chacun. Un rapport, et non une durée : elle dépendrait de ce que fait la machine.
///
/// Chacun a sa place : empilés au même point, ce sont leurs étiquettes, qui s'évitent, que l'on mesurerait.
#[test]
fn beaucoup_de_numeros_se_masquent_vite() {
    let devices = (0..800).map(|rank| {
        let text = format!("remplace FCW{:07}AB", rank + 1);
        let mut own = device(
            rank,
            &format!("SW-{rank}"),
            numbered(&format!("FCW{rank:07}AB"), &format!("INV-{rank:06}"), &text),
        );
        own.position = Position {
            x: f64::from(rank as u32 % 40) * 200.0,
            y: f64::from(rank as u32 / 40) * 200.0,
        };
        own
    });
    let devices: Vec<Device> = devices.collect();
    let taken = |count: usize| {
        let start = std::time::Instant::now();
        let made = listed(devices.iter().take(count).cloned().collect(), NOTHING, true);
        assert!(!String::from_utf8_lossy(&made.bytes[..]).contains("remplace FCW0000001AB"));
        start.elapsed().as_secs_f64()
    };
    // La plus courte de trois, à tour de rôle, et huit petits pour un grand : une machine chargée ralentit les deux pareil.
    let (mut few, mut many) = (f64::INFINITY, f64::INFINITY);
    for _ in 0..3 {
        (few, many) = (
            few.min((0..8).map(|_| taken(100)).sum::<f64>() / 8.0),
            many.min(taken(800)),
        );
    }
    eprintln!("100 : {few:.3} s, 800 : {many:.3} s");
    assert!(many < 16.0 * few, "{few} puis {many}");

    // Renoncer l'arrête, à chaque étape.
    let document = Document::new("Siège", devices, Vec::new()).unwrap();
    let subject = Subject {
        saving: Session::new(document).saving(),
        name: "Siège".to_owned(),
    };
    let wish = Wish {
        hides_numbers: true,
        ..Wish::new(Format::Csv, NOTHING)
    };
    for most in [0, 1, 2, 5, 10] {
        let asked = std::cell::Cell::new(0);
        let stops = || asked.replace(asked.get() + 1) >= most;
        let made = make(&subject, wish.clone(), Sight::default(), &stops);
        assert!(matches!(made, Err(crate::exporting::Unmade::Stopped)), "{most}");
    }
}

/// Un tableur enlève les zéros du début et arrondit au-delà de quinze chiffres. Le fichier garde tout, et la fenêtre dit quoi faire.
#[test]
fn les_numeros_qu_un_tableur_abimerait_se_disent() {
    let said = |serial: &str, asset: &str, hides| {
        let made = listed(
            vec![device(0, "SW-1", numbered(serial, asset, ""))],
            NOTHING,
            hides,
        );
        if !hides {
            let row = &read(&made.bytes)[1];
            assert_eq!([&*row[6], &*row[7]], [serial, asset], "le fichier ne change pas");
        }
        made.changes.into_iter().find(|line| line.contains("tableur"))
    };
    let zeros = "un tableur enlève les zéros du début\u{a0}: importez «\u{a0}Numéro de série\u{a0}» en texte";
    assert_eq!(said("00123", "INV-1", false).as_deref(), Some(zeros));
    let long =
        "un tableur arrondit les longs numéros\u{a0}: importez «\u{a0}Numéro d'inventaire\u{a0}» en texte";
    assert_eq!(said("FCW1", "1234567890123456", false).as_deref(), Some(long));
    let both = "un tableur enlève les zéros du début et arrondit les longs numéros\u{a0}: importez «\u{a0}Numéro de \
                série\u{a0}» et «\u{a0}Numéro d'inventaire\u{a0}» en texte";
    assert_eq!(said("00123", "1234567890123456", false).as_deref(), Some(both));
    // Masqués, ils n'y sont plus. Quinze chiffres, un zéro seul ou des lettres ne craignent rien.
    assert_eq!(said("00123", "1234567890123456", true), None);
    for safe in ["123456789012345", "0", "", "00123A", "FCW-00123", "123"] {
        assert_eq!(said(safe, safe, false), None, "{safe}");
    }
}

/// Ce que « À vérifier » dit d'un texte, ce numéro masqué. `in_date` : le texte est la fin de garantie, sinon la description.
fn told(number: &str, text: &str, in_date: bool) -> (String, Vec<String>) {
    let mut own = numbered("", number, if in_date { "" } else { text });
    if in_date {
        own.warranty = text.to_owned();
    }
    let made = listed(vec![device(0, "SW-Lyrane", own)], NOTHING, true);
    let row = read(&made.bytes).remove(1);
    let left = made.left.iter().map(|one| one.text.to_uppercase()).collect();
    (row[if in_date { WARRANTY } else { DESCRIPTION }].clone(), left)
}

/// Quatre signes suffisent : collé à un autre numéro ou à un mot, il reste, et l'avis le dit. Jamais en silence.
#[test]
fn un_numero_de_quatre_signes_ne_reste_pas_en_silence() {
    for text in [
        "INV 4521/4522",
        "4521,4522",
        "4522-4521",
        "SN4521",
        "lot 4521.",
        "4521/12/2028",
        "n°4521:3",
    ] {
        let (written, left) = told("4521", text, false);
        assert!(
            !written.contains("4521") || left == ["4521"],
            "{text} : {written} {left:?}"
        );
    }
    let (written, left) = told("A7X1", "lot SNA7X1-B", false);
    assert!(written.contains("A7X1") && left == ["A7X1"], "{left:?}");
    // Un nombre plus long, un bout d'adresse ou un morceau de date n'est pas ce numéro.
    for (number, text) in [
        ("4521", "145210, 45 21"),
        ("1020", "10.0.10.20/24"),
        ("2028", "fin le 31/12/2028, puis 2028-01"),
    ] {
        let (written, left) = told(number, text, false);
        assert!(written == text && left.is_empty(), "{number} : {left:?}");
    }
}

/// La fin de garantie est un texte libre : un numéro s'y annonce, une date ou une année n'y dit rien.
#[test]
fn un_numero_dans_la_garantie_s_annonce() {
    for (number, text) in [
        ("FCW2140L0AB", "contrat FCW2140L0AB jusqu'au 31/12/2028"),
        ("FCW-2140-L0AB", "contrat FCW2140L0AB"),
        ("4521", "contrat 4521, 2028"),
    ] {
        let (written, left) = told(number, text, true);
        assert_eq!((&*written, left.len()), (text, 1), "{left:?}");
    }
    for text in ["31/12/2028", "2028", "2028-12-31", "décembre 2028"] {
        for number in ["2028", "31/12/2028"] {
            assert_eq!(
                told(number, text, true),
                (text.to_owned(), Vec::new()),
                "{number}"
            );
        }
    }
}

/// Un signe qui ne se voit pas, devant une formule, ne la cache pas.
#[test]
fn un_signe_cache_ne_cache_pas_une_formule() {
    for hidden in ["\u{200b}", "\u{202e}", "\u{2066}", "\u{ad}", "\u{feff} \u{200f}"] {
        for formula in ["=1+1", "@SOMME(A1)", "+cmd"] {
            assert!(
                cell(&format!("{hidden}{formula}")).starts_with('\''),
                "{hidden:?} {formula}"
            );
        }
        assert!(!cell(&format!("{hidden}-40")).starts_with('\''), "{hidden:?}");
    }
}

/// Le tableau dit le statut, l'importance, la garantie et l'emplacement avec les titres et les mots du tiroir.
#[test]
fn les_colonnes_ont_les_mots_du_tiroir() {
    use crate::details::{CRITICALITIES, CRITICALITY, STATUS, STATUSES};
    let all = STATUSES.iter().zip(&CRITICALITIES).enumerate();
    let devices = all.map(|(rank, ((status, _), (criticality, _)))| {
        let own = DeviceDetails {
            status: *status,
            criticality: *criticality,
            warranty: "31/12/2028".to_owned(),
            site: "Siège".to_owned(),
            room: "Local nord".to_owned(),
            rack: "B2".to_owned(),
            rack_unit: "U12".to_owned(),
            ..DeviceDetails::default()
        };
        device(rank, &format!("SW-{rank}"), own)
    });
    let rows = read(&listed(devices.collect(), NOTHING, false).bytes);
    let column = |name: &str| rows[0].iter().position(|own| own == name).unwrap();
    for (rank, ((_, status), (criticality, name))) in STATUSES.iter().zip(&CRITICALITIES).enumerate() {
        let row = &rows[rank + 1];
        assert_eq!(row[column(STATUS)], *status);
        // « Non précisée » n'est pas une valeur : la cellule reste vide.
        let wanted = if criticality.is_some() { *name } else { "" };
        assert_eq!(row[column(CRITICALITY)], wanted);
        for (name, value) in [
            ("Fin de garantie", "31/12/2028"),
            ("Site", "Siège"),
            ("Salle", "Local nord"),
            ("Baie", "B2"),
            ("Place dans la baie", "U12"),
        ] {
            assert_eq!(row[column(name)], value);
        }
    }
}
