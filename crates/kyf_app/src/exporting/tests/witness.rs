//! Un mot témoin dans chaque champ de texte du modèle, cherché ensuite dans chaque format.
//!
//! GARDE : ici, chaque champ est nommé, sans `..`. Un nouveau ne se compile pas tant qu'il n'a pas le sien.

use super::*;
use kyf_model::{
    Area, AreaKind, AreaShape, Cabling, Extent, Note, NoteKind, Page, Patch, PortKind, PortNature, Presence,
    Relation, RelationKind, Settings,
};
use std::sync::Arc;

/// Le numéro cité par les descriptions et les notes, qui s'y remplace.
const REPLACED: &str = "Gnou7001";
/// Celui que citent les autres textes, où il s'annonce.
const TOLD: &str = "Koala5502";
/// Celui d'un membre de la pile.
const STACKED: &str = "Ibis9903";
const NAME: &str = "Tapir01";
const ADDRESS: &str = "10.77.1.1";

/// Les témoins déjà posés.
#[derive(Default)]
struct Witnesses {
    names: Vec<String>,
    addresses: Vec<String>,
    ids: Vec<String>,
    /// Les textes qui se lisent encore, puis combien citent [`TOLD`].
    free: Vec<String>,
    told: usize,
}

impl Witnesses {
    fn id(&mut self) -> ObjectId {
        self.ids.push(format!("Lemur{:02}", self.ids.len() + 1));
        id(self.ids.last().unwrap())
    }

    fn name(&mut self) -> String {
        self.names.push(format!("Tapir{:02}", self.names.len() + 1));
        self.names.last().unwrap().clone()
    }

    fn address(&mut self) -> String {
        self.addresses
            .push(format!("10.77.1.{}", self.addresses.len() + 1));
        self.addresses.last().unwrap().clone()
    }

    fn mac(&mut self) -> String {
        self.addresses
            .push(format!("02:77:aa:00:00:{:02x}", self.addresses.len() + 1));
        self.addresses.last().unwrap().clone()
    }

    fn free(&mut self, number: &str) -> String {
        self.free.push(format!("Okapi{:02}", self.free.len() + 1));
        format!("{} {NAME} {ADDRESS} {number}", self.free.last().unwrap())
    }

    /// Un nom, un lieu, un rôle : un numéro y reste, et se dit.
    fn told(&mut self) -> String {
        self.told += 1;
        self.free(TOLD)
    }

    /// Une description, une note ou le nom d'une zone : un numéro s'y remplace.
    fn prose(&mut self) -> String {
        self.free(REPLACED)
    }

    fn device_details(&mut self) -> DeviceDetails {
        DeviceDetails {
            hostname: self.name(),
            role: self.told(),
            status: Status::Planned,
            criticality: Some(Criticality::Critical),
            vendor: self.told(),
            model: self.told(),
            serial: REPLACED.to_owned(),
            asset_tag: TOLD.to_owned(),
            site: self.told(),
            room: self.told(),
            rack: self.told(),
            rack_unit: self.told(),
            system: self.told(),
            contact: self.told(),
            documentation: self.told(),
            warranty: self.told(),
            gateway: self.address(),
            dns: self.address(),
            vrf: self.told(),
            description: self.prose(),
            notes: self.prose(),
            tags: vec![self.told()],
            members: vec![Member {
                name: self.name(),
                model: self.told(),
                serial: STACKED.to_owned(),
            }],
            properties: vec![Property {
                name: self.told(),
                value: self.prose(),
            }],
        }
    }

    fn port(&mut self, vlan: VlanId) -> Interface {
        Interface {
            id: self.id(),
            name: self.told(),
            kind: PortKind::default(),
            shared: false,
            nature: PortNature::default(),
            role: None,
            disabled: false,
            wired_elsewhere: false,
            speed: None,
            vlans: Some(PortVlans {
                untagged: Some(vlan),
                ..PortVlans::default()
            }),
            address: Some(self.address()),
            details: noted(PortDetails {
                description: self.prose(),
                poe: self.told(),
                macs: vec![self.mac()],
                more_addresses: vec![self.address()],
                parent: None,
            }),
        }
    }

    fn device(&mut self, page: &ObjectId, vlan: VlanId, x: f64) -> Device {
        Device {
            id: self.id(),
            // Un type inconnu, venu d'un fichier, est un texte comme un autre.
            kind: self.told().into(),
            name: self.name(),
            page: Some(page.clone()),
            position: Position { x, y: 0.0 },
            elsewhere: Vec::new(),
            size: kyf_model::DeviceSize::default(),
            address: Some(self.address()),
            interfaces: vec![self.port(vlan)],
            locked: false,
            group: Some(self.id()),
            details: Some(Arc::new(self.device_details())),
        }
    }
}

/// Le schéma, sur deux pages, et ses témoins. Le premier équipement est sur les deux, le deuxième sur la première seulement, et le
/// troisième sur la seconde : un câble va de l'un à l'autre, et chaque page a donc un renvoi.
fn document() -> (Document, Witnesses) {
    let mut own = Witnesses::default();
    let number = VlanId::new(12).unwrap();
    let pages = [(); 2].map(|()| Page {
        id: own.id(),
        name: own.told(),
    });
    let mut devices =
        [(0, 0.0), (0, 900.0), (1, 900.0)].map(|(page, x)| own.device(&pages[page].id, number, x));
    devices[0].elsewhere = vec![Presence {
        page: pages[1].id.clone(),
        position: Position { x: 0.0, y: 0.0 },
    }];
    devices[1].interfaces.push(own.port(number));
    let end = |device: usize, port: usize| End {
        device: devices[device].id.clone(),
        interface: Some(devices[device].interfaces[port].id.clone()),
    };
    let links = [(end(0, 0), end(1, 0), 0), (end(1, 1), end(2, 0), 1)];
    let links = links.map(|(a, b, page)| Link {
        id: own.id(),
        a,
        b,
        medium: Medium::Copper,
        style: None,
        shape: None,
        page: Some(pages[page].id.clone()),
        waypoints: Vec::new(),
        landing: None,
        bend: None,
        elsewhere: Vec::new(),
        speed: None,
        shows_ports: Some(true),
        details: noted(LinkDetails {
            name: own.told(),
            category: own.told(),
            technology: own.told(),
            medium: own.told(),
            description: own.prose(),
            notes: own.prose(),
            status: Status::Maintenance,
            length: Some(3.5),
        }),
    });
    let group = Aggregate {
        id: own.id(),
        device: devices[0].id.clone(),
        name: own.told(),
        members: vec![devices[0].interfaces[0].id.clone()],
        vlans: None,
        lacp: None,
    };
    let areas = [0, 1].map(|page: usize| Area {
        id: own.id(),
        page: Some(pages[page].id.clone()),
        kind: AreaKind::default(),
        shape: AreaShape::default(),
        name: own.prose(),
        position: Position { x: 0.0, y: 400.0 },
        size: Extent {
            width: 400.0,
            height: 300.0,
        },
        color: None,
        locked: false,
        group: Some(own.id()),
    });
    let notes = [0, 1].map(|page: usize| Note {
        id: own.id(),
        page: Some(pages[page].id.clone()),
        kind: NoteKind::default(),
        text: own.prose(),
        position: Position { x: 0.0, y: 800.0 },
        size: None,
        tip: None,
        angle: 0.0,
        color: None,
        // Une image ne suit jamais : voir `ce_qui_ne_se_dessine_pas_encore_se_dit`.
        image: None,
        group: Some(own.id()),
    });
    let relations = [(1, 0), (2, 1)].map(|(other, page): (usize, usize)| Relation {
        id: own.id(),
        kind: RelationKind::default(),
        a: devices[0].id.clone(),
        b: devices[other].id.clone(),
        name: own.told(),
        page: Some(pages[page].id.clone()),
        waypoints: Vec::new(),
        elsewhere: Vec::new(),
        status: Status::Active,
    });
    let settings = Settings {
        title: own.told(),
        vlans: vec![Vlan {
            id: own.id(),
            number,
            name: own.told(),
            color: None,
            details: noted(VlanDetails {
                usage: own.told(),
                description: own.prose(),
                subnets: vec![own.address()],
            }),
        }],
        cabling: Cabling::default(),
        labels: telling().labels(),
        description: own.prose(),
        view: View::Logical,
        ignored: vec![Ignored {
            rule: own.told(),
            objects: vec![Cited {
                object: own.id(),
                port: Some(own.id()),
            }],
        }],
    };
    // Un schéma n'a rien d'autre que ce qu'une différence peut changer.
    let Patch {
        pages: _,
        devices: _,
        links: _,
        aggregates: _,
        areas: _,
        notes: _,
        relations: _,
        settings: _,
    } = Patch::default();
    let made = Document::paged(settings.title, pages.into(), devices.into(), links.into())
        .and_then(|made| made.with_aggregates(vec![group]))
        .and_then(|made| made.with_vlans(settings.vlans))
        .and_then(|made| made.with_areas(areas.into()))
        .and_then(|made| made.with_notes(notes.into()))
        .and_then(|made| made.with_relations(relations.into()))
        .and_then(|made| made.with_description(settings.description))
        .and_then(|made| made.with_ignored(settings.ignored))
        .unwrap()
        .with_cabling(settings.cabling)
        .with_view(settings.view)
        .with_labels(settings.labels);
    (made, own)
}

/// Ces octets en base 64, sans le remplissage de la fin.
fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let all = three
            .iter()
            .enumerate()
            .fold(0, |all, (rank, own)| all | (u32::from(*own) << (16 - 8 * rank)));
        out.extend((0..=three.len()).map(|rank| char::from(SIGNS[(all >> (18 - 6 * rank)) as usize & 63])));
    }
    out
}

/// Ce que devient ce texte au milieu d'autres octets, selon la place où il y commence : les signes qui n'en dépendent pas.
fn inside_base64(bytes: &[u8]) -> impl Iterator<Item = Vec<u8>> {
    (0..3).map(|before| {
        let whole = [&vec![0; before][..], bytes].concat();
        let all = base64(&whole);
        // Le premier signe et le dernier dépendent aussi des voisins.
        let (start, end) = ((before * 8).div_ceil(6), whole.len() * 8 / 6);
        all.as_bytes()[start..end].to_vec()
    })
}

/// Toutes les façons dont un fichier pourrait porter ce texte : UTF-8, UTF-16 dans les deux sens, et en base 64.
fn forms(text: &str) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    for text in [text.to_owned(), text.to_lowercase(), text.to_uppercase()] {
        let wide = |turn: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(turn).collect::<Vec<u8>>();
        let plain = [
            text.as_bytes().to_vec(),
            wide(u16::to_le_bytes),
            wide(u16::to_be_bytes),
        ];
        all.extend(plain.iter().flat_map(|own| inside_base64(own)));
        all.extend(plain);
    }
    all
}

fn is_in(all: &[Vec<u8>], text: &str) -> bool {
    let forms = forms(text);
    let holds = |own: &[u8], form: &[u8]| own.windows(form.len()).any(|part| part == form);
    all.iter().any(|own| forms.iter().any(|form| holds(own, form)))
}

/// Le lecteur de cet essai trouve bien un témoin sous chacune de ses formes.
#[test]
fn un_temoin_se_trouve_sous_toutes_ses_formes() {
    let wide: Vec<u8> = "avant Gnou7001 après"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for before in ["", "a", "ab", "abc"] {
        for bytes in [format!("{before}Gnou7001 après").into_bytes(), wide.clone()] {
            assert!(is_in(std::slice::from_ref(&bytes), REPLACED));
            let text = [before.as_bytes(), &bytes].concat();
            assert!(is_in(&[base64(&text).into_bytes()], REPLACED), "{before}");
            assert!(!is_in(&[bytes, base64(&text).into_bytes()], TOLD));
        }
    }
}

/// Aucune valeur masquée n'est dans aucun format, sous aucune forme, et un numéro qui reste s'annonce. Ni la page que l'on regarde, ni
/// les autres n'y changent rien : un renvoi dit un équipement qui n'est pas sur la sienne.
#[test]
fn aucun_temoin_ne_sort_d_aucun_format() {
    let (document, own) = document();
    let mut session = Session::new(document);
    for page in 0..2 {
        session.go_to_page(page);
        assert_eq!(session.page(), page);
        let beyond = session.sheet().beyond().unwrap();
        assert_eq!(beyond.leads.len(), [1, 2][page], "chaque page a ses renvois");
        nothing_gets_out(&session, &own);
    }
}

fn nothing_gets_out(session: &Session, own: &Witnesses) {
    let subject = Subject {
        saving: session.saving(),
        name: "Plan".to_owned(),
    };
    // Sans masque, tout est dans le nôtre : l'essai sait chercher, et n'a oublié personne.
    let plain = make(&subject, wish(Format::Kyftopo, NOTHING)).unwrap_or_else(|why| panic!("{why:?}"));
    let whole = parts_of(&plain.bytes);
    let all = own.names.iter().chain(&own.addresses).chain(&own.ids);
    for text in all.chain(&own.free) {
        assert!(is_in(&whole, text), "{text}");
    }
    let numbers = [REPLACED, TOLD, STACKED];
    assert!(numbers.iter().all(|text| is_in(&whole, text)));
    // Le retour vers kyfRev n'a ni les relations, ni les points ignorés : le reste y est.
    let back = make(&subject, wish(Format::KyfRev, NOTHING)).unwrap_or_else(|why| panic!("{why:?}"));
    let back = parts_of(&back.bytes);
    assert!(
        own.names
            .iter()
            .chain(&own.addresses)
            .all(|text| is_in(&back, text))
    );
    assert!(numbers.iter().all(|text| is_in(&back, text)));
    // Toutes les pages, puis une seule : un renvoi dit alors une page qui n'est pas dans le fichier.
    let drawings = Format::ALL.into_iter().filter(|format| format.has_pages());
    let parts = drawings.flat_map(|format| [(format, Some(0)), (format, Some(1))]);
    for (format, apart) in Format::ALL.map(|format| (format, None)).into_iter().chain(parts) {
        for hidden in [NAMES, ADDRESSES, BOTH] {
            let mut wish = wish(format, hidden);
            wish.sheets.apart.extend(apart);
            let made = make(&subject, wish).unwrap_or_else(|why| panic!("{why:?}"));
            let what = format!("page {}, {format:?} sans {apart:?}, {hidden:?}", session.page());
            let all = parts_of(&made.bytes);
            let absent = |text: &str| assert!(!is_in(&all, text), "{what} : {text}");
            own.ids.iter().for_each(|text| absent(text));
            if hidden.names {
                own.names.iter().for_each(|text| absent(text));
            }
            if hidden.addresses {
                own.addresses.iter().for_each(|text| absent(text));
            }
            absent(REPLACED);
            absent(STACKED);
            let left = made.left.iter().find(|left| left.text == TOLD);
            let count = left.map_or(0, |left| left.count);
            if format == Format::Kyftopo {
                assert_eq!(count, own.told, "{what}");
                assert!(own.free.iter().all(|text| is_in(&all, text)), "{what}");
            }
            assert!(count > 0 || !is_in(&all, TOLD), "{what} : {TOLD} sans avis");
            assert_eq!(made.left.len(), usize::from(count > 0), "{what}");
        }
    }
}

/// Là où les numéros ont leur case, ils se masquent seuls, membres de pile et notes compris.
#[test]
fn les_numeros_se_masquent_seuls_dans_le_notre_aussi() {
    let (document, own) = document();
    let only = |format, hides_numbers| Wish {
        hides_numbers,
        ..wish(format, NOTHING)
    };
    let subject = Subject {
        saving: Session::new(document).saving(),
        name: "Plan".to_owned(),
    };
    let made = |wish| make(&subject, wish).unwrap_or_else(|why| panic!("{why:?}"));
    for (format, count) in [(Format::Kyftopo, 9), (Format::KyfRev, 9), (Format::Csv, 6)] {
        let all = parts_of(&made(only(format, true)).bytes);
        assert!(!is_in(&all, REPLACED) && !is_in(&all, STACKED), "{format:?}");
        assert!(is_in(&all, &own.names[0]) && is_in(&all, &own.addresses[0]));
        let plain = made(only(format, false));
        assert!(is_in(&parts_of(&plain.bytes), REPLACED));
        assert_eq!(plain.numbers, count, "{format:?}");
    }
    // Sans numéro, il n'y a rien à masquer : c'est l'original, entier.
    let bare = self::subject(telling());
    let same = make(&bare, only(Format::Kyftopo, true)).unwrap_or_else(|why| panic!("{why:?}"));
    assert_eq!(*same.bytes, *bare.saving.copied().unwrap());
}

/// Ce qu'une version plus récente a écrit, et que celle-ci ne sait pas lire, ne suit pas un fichier masqué, même de ses seuls numéros.
#[test]
fn l_inconnu_ne_suit_pas_un_fichier_masque() {
    let words = include_bytes!("../../../../../testdata/format/mots-inconnus.kyftopo");
    let opened = kyf_format::read(words).unwrap();
    assert!(opened.kept.has_unknown());
    let mut devices = opened.document.devices().to_vec();
    devices[0].details = noted(DeviceDetails {
        serial: REPLACED.to_owned(),
        ..DeviceDetails::default()
    });
    let own = Document::new("Plan", devices, Vec::new()).unwrap();
    let subject = Subject {
        saving: Session::reopened(own, &Hints::default(), opened.kept, Access::Write).saving(),
        name: "Plan".to_owned(),
    };
    for (hidden, hides_numbers) in [
        (NOTHING, false),
        (NOTHING, true),
        (NAMES, true),
        (ADDRESSES, true),
    ] {
        let wish = Wish {
            hides_numbers,
            ..wish(Format::Kyftopo, hidden)
        };
        let made = make(&subject, wish).unwrap_or_else(|why| panic!("{why:?}"));
        let again = kyf_format::read(&made.bytes).unwrap();
        assert_eq!(again.kept.has_unknown(), !hides_numbers);
        assert_eq!(is_in(&parts_of(&made.bytes), REPLACED), !hides_numbers);
        let says = made.changes.iter().any(|line| line.contains("plus récente"));
        assert_eq!(says, hides_numbers, "{:?}", made.changes);
    }
}

/// Sous les cases, chaque format nomme ce que l'on y lit encore, et rien d'autre.
#[test]
fn ce_qui_reste_lisible_est_vrai_pour_chaque_format() {
    let (document, _) = document();
    let subject = subject(document);
    let stays = |format, hidden, hides_numbers| {
        let wish = Wish {
            hides_numbers,
            ..wish(format, hidden)
        };
        make(&subject, wish)
            .unwrap_or_else(|why| panic!("{why:?}"))
            .stays_whole
    };
    let numbers = "les numéros de série, les numéros d'inventaire, ";
    for (shown, hides) in [("", true), (numbers, false)] {
        let said = stays(Format::Kyftopo, BOTH, hides);
        let end = format!(
            "les textes des notes, les contacts, les lieux, les liens, {shown}les notes d'équipements et de câbles, les descriptions, les \
             fabricants et modèles, les systèmes et leurs versions, les étiquettes d'équipements, les statuts, les criticités, les \
             longueurs de câbles, les champs ajoutés, les autres détails, les numéros de VLAN."
        );
        assert!(said.ends_with(&end), "{said}");
        let said = stays(Format::Csv, BOTH, hides);
        let end = format!(
            "Restent lisibles\u{a0}: le nom du fichier, les noms de pages et de types inconnus, les lieux, {shown}les \
             descriptions, les fabricants et modèles, les statuts, les criticités, les autres détails."
        );
        assert_eq!(said, end);
    }
    // Un dessin n'a aucun détail.
    for format in [
        Format::DrawIo,
        Format::Visio,
        Format::Svg,
        Format::Png,
        Format::Pdf,
    ] {
        let said = stays(format, BOTH, true);
        for word in ["descriptions", "modèles", "systèmes", "inventaire", "série"] {
            assert!(!said.contains(word), "{format:?} : {said}");
        }
    }
}

/// Ce qui se perd ne se dit qu'une fois, quelle que soit la page : un port dont le câble mène ailleurs n'est pas un port sans câble.
#[test]
fn une_perte_ne_se_dit_qu_une_fois() {
    let (document, _) = document();
    for page in 0..document.page_count() {
        for format in Format::ALL {
            let mut session = Session::new(document.clone());
            session.go_to_page(page);
            let subject = Subject {
                saving: session.saving(),
                name: "Plan".to_owned(),
            };
            let made = make(&subject, wish(format, NOTHING)).unwrap_or_else(|why| panic!("{why:?}"));
            let case = format!("{format:?}, page {page} : {:?}", made.changes);
            let once: HashSet<&String> = made.changes.iter().collect();
            assert_eq!(once.len(), made.changes.len(), "{case}");
            let is_drawing = matches!(format, Format::DrawIo | Format::Visio);
            let count = |text: &str| made.changes.iter().filter(|line| line.contains(text)).count();
            assert_eq!(count("numéros de série"), usize::from(is_drawing), "{case}");
            // Un câble de l'une à l'autre, et un équipement sur les deux. Une image nomme donc l'autre page.
            let has_exits = is_drawing || format.is_picture();
            assert_eq!(count("renvoi"), usize::from(has_exits), "{case}");
            assert_eq!(count("plusieurs pages"), usize::from(is_drawing), "{case}");
            assert_eq!(count("sans câble"), 0, "{case}");
            assert!(!(is_drawing && made.lacks.is_some()), "{case}");
        }
    }
}

/// Un point ignoré suit le fichier masqué sans l'empreinte de ce qui le faisait parler : essayer toutes les adresses la retrouverait.
#[test]
fn l_empreinte_d_un_point_ignore_ne_suit_pas_un_fichier_masque() {
    use crate::review::{Rule, ignored, review};
    let mut devices = crate::samples::siege().unwrap().devices().to_vec();
    for device in devices.iter_mut().rev().take(2) {
        device.address = Some("10.0.10.7/24".to_owned());
    }
    let plan = Arc::new(Document::new("Plan", devices, Vec::new()).unwrap());
    let found = review(&plan).findings;
    let clash = found.iter().find(|own| own.rule == Rule::SameAddress).unwrap();
    let mut session = Session::new(Document::clone(&plan));
    session.play(&ignored::ignore(&plan, clash)).unwrap();
    let print = session.document().ignored()[0].rule.clone();
    assert!(print.starts_with("adresse:"));
    let subject = subject(session.document().clone());
    for (hidden, stays) in [(NOTHING, true), (NAMES, false), (ADDRESSES, false)] {
        let made = make(&subject, wish(Format::Kyftopo, hidden)).unwrap_or_else(|why| panic!("{why:?}"));
        assert_eq!(is_in(&parts_of(&made.bytes), &print), stays);
    }
}
