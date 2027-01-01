//! Plusieurs pages dans un même fichier.

use super::*;
use crate::to_kyfrev::tests::agency;
use kyf_model::{Page, Presence};
use std::sync::Arc;

/// Les pages de ce schéma, prêtes à écrire.
pub(crate) struct Ready {
    pages: Vec<(ObjectId, String, Arc<Document>, Layout)>,
}

impl Ready {
    /// Celles de ces rangs.
    pub(crate) fn of(document: &Document, ranks: &[usize]) -> Self {
        let whole = Arc::new(document.clone());
        let pages = ranks.iter().map(|rank| {
            let (page, sheet) = (&whole.pages()[*rank], whole.on_page(*rank));
            let layout = kyf_layout::layout(&sheet);
            (page.id.clone(), page.name.clone(), sheet, layout)
        });
        Self {
            pages: pages.collect(),
        }
    }

    pub(crate) fn sheets(&self) -> Vec<Sheet<'_>> {
        let pages = self.pages.iter();
        let pages = pages.map(|(id, name, document, layout)| Sheet {
            id,
            name,
            document,
            layout,
        });
        pages.collect()
    }
}

pub(crate) const LOOK: Look = Look {
    theme: Theme::Light,
    legend: true,
};

/// Trois pages où un nom de page et un nom d'équipement portent des signes du format, et où le dernier renvoi en regroupe deux.
pub(crate) fn odd() -> Document {
    let agency = agency();
    let pages = [
        ("p1", "A & \"B\" <c>"),
        ("p2", "a & \"b\" <C>"),
        ("p3", "Une page dont le nom est vraiment très long"),
    ];
    let pages = pages.map(|(own, name)| Page {
        id: id(own),
        name: name.to_owned(),
    });
    let mut devices = agency.devices().to_vec();
    for (rank, name) in [
        "srv <1>",
        "srv \"2\"; et la suite d'un nom trop long pour un cadre",
    ]
    .into_iter()
    .enumerate()
    {
        devices.push(Device {
            page: Some(id("p3")),
            ..Device::new(id(&format!("s{rank}")), "serveur", name, at(rank as f64 * 200.0))
        });
    }
    let mut links = agency.links().to_vec();
    for (own, from, to) in [("m1", "rt", "s0"), ("m2", "rt", "s1"), ("m3", "ap", "s1")] {
        let page = agency.device(&id(from)).unwrap().page.clone();
        links.push(Link {
            page,
            ..Link::new(
                id(own),
                End::from(id(from)),
                End::from(id(to)),
                Medium::SingleModeFiber,
            )
        });
    }
    Document::paged(agency.title(), pages.to_vec(), devices, links)
        .and_then(|own| own.with_aggregates(agency.aggregates().to_vec()))
        .and_then(|own| own.with_vlans(agency.vlans().to_vec()))
        .unwrap()
        .with_labels(all_labels())
}

/// Écrit ces pages, relit chacune, et la compare à ce que montre l'écran.
fn check_sheets(name: &str, document: &Document, ranks: &[usize]) -> Export {
    let ready = Ready::of(document, ranks);
    let sheets = ready.sheets();
    let export = write_pages(&sheets, LOOK).unwrap();
    check_syntax(name, &export.text);
    let import = drawio::read(export.text.as_bytes()).unwrap();
    let pages = import.split();
    assert_eq!(pages.len(), sheets.len(), "{name}");
    for (sheet, page) in sheets.iter().zip(&pages) {
        assert_eq!(page.name, one_line(sheet.name), "{name}");
        // Seule, la page a le même compte rendu que dans un fichier à elle.
        let alone = write_pages(&[*sheet], LOOK).unwrap();
        // Une page vide n'a pas de place où poser une légende.
        if sheet.document.devices().is_empty() {
            assert!(page.document.devices().is_empty(), "{name}");
            continue;
        }
        check_read(name, sheet.document, &LOOK.options(), &alone.report, page, false);
    }
    export
}

/// Les cadres des renvois : leur texte, et le rang de la page où ils mènent.
fn exits(text: &str) -> Vec<(String, Option<usize>)> {
    let xml = roxmltree::Document::parse(text).unwrap();
    let ids: Vec<&str> = xml
        .descendants()
        .filter(|node| node.has_tag_name("diagram"))
        .map(|node| node.attribute("id").unwrap())
        .collect();
    let frames = xml
        .descendants()
        .filter(|node| node.attribute("decor") == Some("renvoi") && node.attribute("label") != Some(""));
    let frames = frames.map(|node| {
        let target = node.attribute("link").map(|link| {
            let id = link.strip_prefix("data:page/id,").unwrap();
            ids.iter().position(|own| *own == id).expect("la page existe")
        });
        (node.attribute("label").unwrap().to_owned(), target)
    });
    frames.collect()
}

#[test]
fn chaque_page_se_relit_comme_a_l_ecran() {
    let report = check_sheets("agence", &agency(), &[0, 1, 2]).report;
    // Le cœur est sur deux pages, et ne compte qu'une fois.
    assert_eq!((report.shown.devices, report.shown.links), (4, 3));
    assert_eq!(report.shown.vlans, 2);
    assert_eq!(report.count(Loss::SharedDevice), 1);
    assert_eq!(report.count(Loss::Lock), 1);
    assert_eq!(report.count(Loss::Aggregate), 1);
    assert_eq!(report.count(Loss::Negotiation), 1);
    assert_eq!(report.count(Loss::PortAddress), 1);
    assert_eq!(report.count(Loss::TitleOff), 1);
    // Un seul câble n'est dessiné en entier nulle part.
    assert_eq!((report.count(Loss::Exit), report.count(Loss::DeadExit)), (1, 0));
    let odd = check_sheets("signes", &odd(), &[0, 1, 2]);
    assert_eq!(odd.report.count(Loss::Exit), 4);
}

#[test]
fn un_renvoi_mene_a_sa_page() {
    let all = Ready::of(&odd(), &[0, 1, 2]);
    let text = write_pages(&all.sheets(), LOOK).unwrap().text;
    let targets: Vec<Option<usize>> = exits(&text).into_iter().map(|(_, target)| target).collect();
    // De la première page : le routeur vers l'étage, puis vers les serveurs, et le cœur vers l'étage.
    let count = |page: usize| targets.iter().filter(|own| **own == Some(page)).count();
    assert!(count(0) >= 2 && count(1) >= 2 && count(2) >= 2, "{targets:?}");
    assert!(targets.iter().all(Option::is_some));
    let said: Vec<String> = exits(&text).into_iter().map(|(label, _)| label).collect();
    let has = |part: &str| said.iter().any(|label| label.contains(part));
    assert!(has("2 équipements"), "{said:?}");
    // Le plan coupe ce nom ; le fichier, jamais.
    assert!(
        has("srv &quot;2&quot;; et la suite d'un nom trop long pour un cadre"),
        "{said:?}"
    );
    assert!(has("A &amp; &quot;B&quot; &lt;c&gt;"), "{said:?}");
}

/// Une page laissée n'a pas de lien vers elle : le texte reste, et c'est dit.
#[test]
fn un_renvoi_vers_une_page_absente_garde_son_texte() {
    let two = Ready::of(&odd(), &[0, 1]);
    let export = write_pages(&two.sheets(), LOOK).unwrap();
    let dead: Vec<_> = exits(&export.text)
        .into_iter()
        .filter(|(_, target)| target.is_none())
        .collect();
    assert_eq!(dead.len(), 2);
    assert!(
        dead.iter()
            .all(|(label, _)| label.contains("Une page dont le nom"))
    );
    assert_eq!(export.report.count(Loss::DeadExit), 2);
    let one = Ready::of(&odd(), &[2]);
    let export = write_pages(&one.sheets(), LOOK).unwrap();
    assert_eq!(
        read_back(&export.text).name,
        "Une page dont le nom est vraiment très long"
    );
    assert!(exits(&export.text).iter().all(|(_, target)| target.is_none()));
}

/// Une page sans renvoi s'écrit comme un schéma d'une page, à son nom près.
#[test]
fn une_page_seule_a_les_memes_octets() {
    for (name, document) in samples() {
        let layout = kyf_layout::layout(&document);
        let sheet = Sheet {
            document: &document,
            layout: &layout,
            id: &id("p1"),
            name: document.title(),
        };
        let (one, pages) = (
            export(&document, &Options::default()),
            write_pages(&[sheet], LOOK).unwrap(),
        );
        assert_eq!(one.text, pages.text, "{name}");
    }
}

/// Tous les textes du fichier sont annoncés : ce qui masque et ce qui avertit partent de cette liste.
#[test]
fn chaque_texte_ecrit_est_annonce() {
    for ranks in [&[0, 1, 2][..], &[0, 1], &[2]] {
        let ready = Ready::of(&odd(), ranks);
        let sheets = ready.sheets();
        let texts = texts_of(&sheets, LOOK);
        let said = |place: Place| {
            let own = texts.iter().filter(move |(own, _)| *own == place);
            own.map(|(_, text)| *text).collect::<Vec<_>>()
        };
        let document = odd();
        let text = write_pages(&sheets, LOOK).unwrap().text;
        for device in document.devices() {
            let is_written = text.contains(&xml::Escaped(&device.name).to_string())
                || text.contains(&xml::Escaped(&xml::Escaped(&device.name).to_string()).to_string());
            let count = said(Place::DeviceName)
                .iter()
                .filter(|own| **own == device.name)
                .count();
            assert_eq!(count, usize::from(is_written), "{} {ranks:?}", device.name);
        }
        let names: HashSet<&str> = said(Place::PageName).into_iter().collect();
        assert_eq!(names.len(), said(Place::PageName).len());
        for page in document.pages() {
            let is_written = text.contains(&xml::Escaped(&page.name).to_string())
                || text.contains(&xml::Escaped(&xml::Escaped(&page.name).to_string()).to_string());
            assert_eq!(names.contains(&*page.name), is_written, "{} {ranks:?}", page.name);
        }
        assert!(said(Place::Title).is_empty() && !text.contains(document.title()));
    }
}

/// Au hasard : deux pages prises au même schéma, avec un équipement sur les deux.
#[test]
fn des_pages_au_hasard_se_relisent() {
    for seed in 0..40 {
        let document = Random::new(seed).document();
        let pages = ["h1", "h2"].map(|own| Page {
            id: id(own),
            name: format!("Page {own}"),
        });
        let devices = document
            .devices()
            .iter()
            .enumerate()
            .map(|(rank, device)| Device {
                page: Some(pages[rank % 2].id.clone()),
                elsewhere: if rank % 5 == 0 {
                    vec![Presence {
                        page: pages[1 - rank % 2].id.clone(),
                        position: device.position,
                    }]
                } else {
                    Vec::new()
                },
                ..device.clone()
            });
        let links = document.links().iter().cloned().map(|link| Link {
            page: Some(pages[0].id.clone()),
            ..link
        });
        let Ok(paged) = Document::paged(
            document.title(),
            pages.to_vec(),
            devices.collect(),
            links.collect(),
        ) else {
            panic!("{seed}");
        };
        let paged = paged
            .with_vlans(document.vlans().to_vec())
            .and_then(|own| own.with_aggregates(document.aggregates().to_vec()))
            .unwrap()
            .with_labels(document.labels())
            .with_cabling(document.cabling());
        check_sheets(&format!("graine {seed}"), &paged, &[0, 1]);
    }
}

/// Chaque page tient dans un fichier ; les deux, non. C'est le fichier entier qui se mesure.
#[test]
fn deux_pages_trop_grosses_ensemble_sont_refusees() {
    let document = Document::new("", Vec::new(), Vec::new()).unwrap();
    let (layout, long) = (kyf_layout::layout(&document), "P".repeat(MAX_BYTES / 2 + 1));
    let ids = [id("p1"), id("p2")];
    let sheets = ids.each_ref().map(|id| Sheet {
        document: &document,
        layout: &layout,
        id,
        name: &long,
    });
    assert!(write_pages(&sheets[..1], LOOK).is_ok());
    assert_eq!(write_pages(&sheets, LOOK).unwrap_err(), WriteError::TooLarge);
}
