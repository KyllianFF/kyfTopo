//! Un schéma de plusieurs pages : ce qui s'écrit, ce qui demeure, ce qui est refusé.

use super::*;
use kyf_format::{Access, MAX_KEPT, Newer, Route, RouteShape};
use kyf_model::*;

const PAGED: &str = r#"{"format":1,"requires":["pages"],"writer":"0"}"#;

/// Deux pages, deux équipements sur les deux, un câble : `device` s'ajoute à « a », `link` au câble, `more` à la racine.
fn two(device: &str, link: &str, more: &str) -> String {
    format!(
        r#"{{"pages":[{{"id":"p","name":"Une"}},{{"id":"q","name":"Deux"}}],"devices":[
        {{"id":"a","kind":"","at":[0,0]{device}}},
        {{"id":"b","kind":"","at":[9,0],"elsewhere":[{{"page":"q","at":[1,1]}}]}}],
        "links":[{{"id":"l","a":["a"],"b":["b"]{link}}}]{more}}}"#
    )
}

const ON_BOTH: &str = r#","elsewhere":[{"page":"q","at":[5,5]}]"#;

fn refused(text: &str) -> &'static str {
    match open_text(text) {
        Err(FormatError::Model(error)) => error.code(),
        other => code(other),
    }
}

#[test]
fn seul_un_schema_de_plusieurs_pages_demande_de_les_connaitre() {
    let manifest = |pages: usize| {
        let page = |rank: usize| Page {
            id: ObjectId::new(format!("p{rank}")),
            name: String::new(),
        };
        let document = Document::paged("", (0..pages).map(page).collect(), vec![], vec![]).unwrap();
        let bytes = save(&document, &Kept::default(), &Routes::new());
        let opened = kyf_format::read(&bytes).unwrap();
        assert_eq!((opened.access, opened.document), (Access::Write, document));
        String::from_utf8(entry(&bytes, "manifest.json")).unwrap()
    };
    for count in [0, 1] {
        assert!(manifest(count).starts_with(r#"{"format":1,"requires":[],"#));
    }
    assert!(manifest(2).starts_with(r#"{"format":1,"requires":["pages"],"#));
    // Une fonction inconnue à côté des pages reste la seule dite.
    let both = r#"{"format":1,"requires":["pages","calques"]}"#;
    let opened = kyf_format::read(&file(both, "{}", &[])).unwrap();
    let names = vec!["calques".to_owned()];
    assert_eq!(opened.access, Access::Newer(Newer::Requires(names)));
}

/// Un autre programme qui change l'ordre des pages ne déplace alors aucun objet.
#[test]
fn des_deux_pages_chaque_objet_dit_la_sienne() {
    let opened = open_text(&two("", r#","page":"q""#, "")).unwrap();
    // Absente du fichier, c'est la première.
    assert!(
        opened
            .document
            .devices()
            .iter()
            .all(|device| device.page.is_none())
    );
    let bytes = rewrite(&opened);
    let text = text_of(&bytes);
    for line in [
        r#"{"id":"a","kind":"","name":"","page":"p","at":[0,0]}"#,
        r#"{"id":"b","kind":"","name":"","page":"p","at":[9,0],"elsewhere""#,
        r#"{"id":"l","a":["a"],"b":["b"],"page":"q"}"#,
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    assert!(text.len() <= opened.document.size());
    let again = kyf_format::read(&bytes).unwrap();
    assert!(again == said(&opened) && rewrite(&again) == bytes);
    // Une seule page : chacun garde ce qu'il disait.
    let one = r#"{"pages":[{"id":"p","name":""}],"devices":[{"id":"a","kind":"","name":"","at":[0,0]},{"id":"b","kind":"","name":"","page":"p","at":[0,0]}]}"#;
    let text = text_of(&rewrite(&open_text(one).unwrap())).replace('\n', "");
    assert!(text.ends_with(&one[1..]), "{text}");
}

/// Une place ou un tracé sans rien à en retenir compte aussi : sinon, un petit fichier en ferait lire des millions.
#[test]
fn les_lignes_d_autres_pages_ont_leur_borne() {
    let join = |lines: Vec<String>| lines.join(",");
    let pages = join(
        (0..MAX_PAGES)
            .map(|rank| format!(r#"{{"id":"p{rank}"}}"#))
            .collect(),
    );
    let bare = join(
        (1..MAX_PAGES)
            .map(|rank| format!(r#"{{"page":"p{rank}"}}"#))
            .collect(),
    );
    let with = |count: usize| {
        let link = |rank: usize| format!(r#"{{"id":"l{rank}","a":["d"],"b":["d"],"elsewhere":[{bare}]}}"#);
        let links = join((0..count).map(link).collect());
        open_text(&format!(
            r#"{{"pages":[{pages}],"devices":[{{"id":"d","kind":"","at":[0,0]}}],"links":[{links}]}}"#
        ))
    };
    let full = 1_000_000 / (MAX_PAGES - 1);
    assert_eq!(code(with(full)), "");
    assert_eq!(code(with(full + 1)), "FMT-015");
}

#[test]
fn un_schema_d_une_page_s_ecrit_comme_avant() {
    let text = r#"{"title":"","devices":[{"id":"a","kind":"","name":"","at":[0,0]},{"id":"b","kind":"","name":"","at":[9,0]}],"links":[{"id":"l","a":["a"],"b":["b"],"route":["verticalZ",0,1,0]}]}"#;
    let written = text_of(&rewrite(&open_text(text).unwrap()));
    assert_eq!(written.replace('\n', ""), text);
    for word in ["pages", "page", "elsewhere"] {
        assert!(!written.contains(word), "{word}");
    }
}

#[test]
fn l_inconnu_d_une_autre_page_demeure() {
    let device = r#","elsewhere":[{"page":"q","at":[5,5],"angle":90,"tag":{"b":1,"a":[]}}]"#;
    let link = r#","elsewhere":[{"page":"q","gauge":[1,2],"landing":{"diagonal":3}}]"#;
    let opened = open_text(&two(device, link, "")).unwrap();
    assert_eq!(opened.access, Access::Write);
    // Rien que l'on sache dessiner : le document n'a pas de tracé là.
    assert!(opened.document.links()[0].elsewhere.is_empty());
    let bytes = rewrite(&opened);
    let text = text_of(&bytes);
    for kept in [
        r#"{"page":"q","at":[5,5],"angle":90,"tag":{"b":1,"a":[]}}"#,
        r#"{"page":"q","landing":{"diagonal":3},"gauge":[1,2]}"#,
    ] {
        assert!(text.contains(kept), "{kept}\n{text}");
    }
    let again = kyf_format::read(&bytes).unwrap();
    assert!(again == said(&opened) && rewrite(&again) == bytes);

    // Un palier choisi sur cette page remplace le mot, et lui seul ; annuler le rend.
    let before = opened.document.links()[0].clone();
    let mut after = before.clone();
    after.elsewhere.push(Trace {
        page: ObjectId::new("q"),
        waypoints: Vec::new(),
        landing: Some(Landing::Vertical(4.0)),
        bend: None,
    });
    let patch = Patch {
        links: vec![Change::replaced(0, before, after)],
        ..Patch::default()
    };
    let changed = opened.document.apply(&patch).unwrap();
    let mut kept = opened.kept.clone();
    let forgotten = kept.replaced_by(&patch);
    assert!(!forgotten.is_empty());
    kept.forget(&forgotten);
    let text = text_of(&save(&changed, &kept, &opened.routes));
    assert!(
        text.contains(r#"{"page":"q","landing":{"vertical":4},"gauge":[1,2]}"#),
        "{text}"
    );
    kept.give_back(&forgotten);
    assert!(save(&opened.document, &kept, &opened.routes) == bytes);

    // Sans cette page, rien ne la cite plus.
    let mut devices = opened.document.devices().to_vec();
    devices.iter_mut().for_each(|device| device.elsewhere.clear());
    let pages = opened.document.pages()[..1].to_vec();
    let alone = Document::paged("", pages, devices, opened.document.links().to_vec()).unwrap();
    let text = text_of(&save(&alone, &opened.kept, &opened.routes));
    assert!(!text.contains("gauge") && !text.contains("angle"), "{text}");
}

/// Sa page retirée, un câble passe sur une autre : le palier inconnu qu'il y avait devient le sien, à la place de celui de la page partie.
#[test]
fn un_palier_inconnu_attend_le_cable_sur_sa_page() {
    for own in ["", r#","landing":{"spiral":1}"#] {
        let link = format!(r#"{own},"elsewhere":[{{"page":"q","landing":{{"diagonal":3}}}}]"#);
        let opened = open_text(&two(ON_BOTH, &link, "")).unwrap();
        let start = rewrite(&opened);
        let lone = |document: &Document, page: Option<&str>| {
            let page = page.map(ObjectId::new);
            let mut devices = document.devices().to_vec();
            for device in &mut devices {
                (device.page, device.elsewhere) = (page.clone(), Vec::new());
            }
            let mut links = document.links().to_vec();
            links[0].page.clone_from(&page);
            (devices, links)
        };
        let (devices, links) = lone(&opened.document, Some("q"));
        let pages = opened.document.pages()[1..].to_vec();
        let after = Document::paged("", pages, devices, links).unwrap();
        let patch = opened.document.changes_to(&after);
        let mut kept = opened.kept.clone();
        let words = kept.replaced_by(&patch);
        kept.forget(&words);
        let text = text_of(&save(&after, &kept, &Routes::new()));
        let line = r#""page":"q","landing":{"diagonal":3}}"#;
        assert!(text.contains(line) && !text.contains("spiral"), "{text}");
        // Le fichier d'un schéma dont la seule page n'a plus de nom le garde aussi.
        let (devices, links) = lone(&after, None);
        let bare = Document::new("", devices, links).unwrap();
        let text = text_of(&save(&bare, &kept, &Routes::new()));
        assert!(text.contains(r#""b":["b"],"landing":{"diagonal":3}}"#), "{text}");

        // Un palier choisi ensuite le remplace, et chaque annulation rend ce qu'il y avait.
        let mut links = after.links().to_vec();
        links[0].landing = Some(Landing::Vertical(4.0));
        let (pages, devices) = (after.pages().to_vec(), after.devices().to_vec());
        let chosen = Document::paged("", pages, devices, links).unwrap();
        let moved = kept.clone();
        let choice = kept.replaced_by(&after.changes_to(&chosen));
        kept.forget(&choice);
        let text = text_of(&save(&after, &kept, &Routes::new()));
        assert!(!text.contains("landing"), "{text}");
        kept.give_back(&choice);
        assert_eq!(kept, moved);
        kept.give_back(&words);
        assert!(save(&opened.document, &kept, &opened.routes) == start);
        // Rétablir refait le même chemin.
        kept.forget(&words);
        assert_eq!(kept, moved);
    }
}

#[test]
fn un_mot_remplace_ne_laisse_pas_une_page_vide() {
    let link = r#","elsewhere":[{"page":"q","landing":{"diagonal":3}}]"#;
    let opened = open_text(&two(ON_BOTH, link, "")).unwrap();
    let before = opened.document.links()[0].clone();
    let mut after = before.clone();
    after.elsewhere = vec![Trace {
        page: ObjectId::new("q"),
        waypoints: Vec::new(),
        landing: Some(Landing::Vertical(4.0)),
        bend: None,
    }];
    let patch = Patch {
        links: vec![Change::replaced(0, before, after)],
        ..Patch::default()
    };
    let mut kept = opened.kept.clone();
    kept.forget(&kept.replaced_by(&patch));
    // Le palier choisi, puis ôté par un autre geste : il ne reste rien à dire de cette page.
    let text = text_of(&save(&opened.document, &kept, &opened.routes));
    assert!(text.contains(r#""b":["b"],"page":"p"}"#), "{text}");
}

#[test]
fn une_route_se_retient_page_par_page() {
    let route = r#""route":["verticalZ",0,7,0]"#;
    let on = |device: &str, more: &str| {
        let link = format!(r#","elsewhere":[{{"page":"q",{more}}}]"#);
        open_text(&two(device, &link, "")).unwrap()
    };
    let id = ObjectId::new("l");
    let found = |opened: &Opened| opened.routes.get(1, &id).map(|route| route.end);
    assert_eq!(found(&on(ON_BOTH, route)), Some(7.0));
    // Un tracé fait à la main passe avant.
    assert_eq!(found(&on(ON_BOTH, &format!(r#"{route},"points":[[1,1]]"#))), None);
    assert_eq!(found(&on(ON_BOTH, &format!(r#"{route},"bend":3"#))), Some(7.0));
    // Le câble ne se dessine pas sur cette page : rien à retenir, et rien ne change en se réécrivant.
    let absent = on("", route);
    assert_eq!(found(&absent), None);
    assert_eq!(kyf_format::read(&rewrite(&absent)).unwrap(), said(&absent));

    // Une route donnée pour une page où le câble n'est pas, ou qui n'existe pas, ne s'écrit pas.
    let mut routes = Routes::new();
    let straight = Route {
        shape: RouteShape::VerticalL,
        start: 0.0,
        end: 0.0,
        middle: 0.0,
        landing: None,
    };
    routes.set(1, id.clone(), straight);
    routes.set(7, id.clone(), straight);
    assert_eq!((routes.len(), routes.get(7, &id)), (2, Some(&straight)));
    let text = text_of(&save(&absent.document, &Kept::default(), &routes));
    assert!(!text.contains("route"), "{text}");
}

#[test]
fn une_page_mal_citee_est_refusee() {
    let device = |more: &str| refused(&two(more, "", ""));
    let link = |more: &str| refused(&two(ON_BOTH, more, ""));
    assert_eq!(device(r#","page":"q","elsewhere":[{"page":"p","at":[1,1]}]"#), "");
    assert_eq!(device(r#","page":"z""#), "MDL-015");
    assert_eq!(device(r#","elsewhere":[{"page":"z","at":[1,1]}]"#), "MDL-015");
    assert_eq!(device(r#","elsewhere":[{"page":"p","at":[1,1]}]"#), "MDL-017");
    let twice = r#","elsewhere":[{"page":"q","at":[1,1]},{"page":"q","at":[1,1]}]"#;
    assert_eq!(device(twice), "MDL-017");
    assert_eq!(
        device(r#","elsewhere":[{"page":"q","at":[1,100001]}]"#),
        "MDL-003"
    );
    assert_eq!(link(r#","page":"z""#), "MDL-015");
    // Même sans rien à en retenir.
    assert_eq!(link(r#","elsewhere":[{"page":"z"}]"#), "MDL-015");
    assert_eq!(link(r#","elsewhere":[{"page":"p","x":1}]"#), "MDL-017");
    assert_eq!(link(r#","elsewhere":[{"page":"q"},{"page":"q"}]"#), "MDL-017");
    assert_eq!(link(r#","elsewhere":[{"page":"q","bend":2001}]"#), "MDL-004");
    assert_eq!(
        link(r#","elsewhere":[{"page":"q","landing":{"vertical":-1000001}}]"#),
        "MDL-004"
    );
    assert_eq!(link(r#","elsewhere":[{"page":"q"}]"#), "");
    for broken in [
        r#","elsewhere":[{"page":"q"}]"#,
        r#","elsewhere":[{"at":[1,1]}]"#,
        r#","elsewhere":[{"page":1,"at":[1,1]}]"#,
        r#","elsewhere":[{"page":"q","at":[1]}]"#,
        r#","elsewhere":{"page":"q"}"#,
        r#","elsewhere":null"#,
        r#","page":null"#,
    ] {
        let error = open_text(&two(broken, "", "")).unwrap_err();
        assert!(
            matches!(error, FormatError::InvalidField { .. }),
            "{broken} : {error}"
        );
    }
    let doubled = r#","elsewhere":[{"page":"q","at":[1,1],"x":1,"x":1}]"#;
    assert_eq!(code(open_text(&two(doubled, "", ""))), "FMT-013");
    // Citer une page sans en déclarer aucune, ou donner deux fois son identifiant.
    assert_eq!(
        refused(r#"{"devices":[{"id":"a","kind":"","at":[0,0],"page":"p"}]}"#),
        "MDL-015"
    );
    assert_eq!(refused(r#"{"pages":[{"id":"p"},{"id":"p"}]}"#), "MDL-001");
    assert_eq!(
        refused(r#"{"pages":[{"id":"a"}],"devices":[{"id":"a","kind":"","at":[0,0]}]}"#),
        "MDL-001"
    );
    assert_eq!(refused(r#"{"pages":[{"id":""}]}"#), "MDL-011");
}

#[test]
fn les_pages_ont_leurs_bornes() {
    let many =
        |count: usize, item: &dyn Fn(usize) -> String| (0..count).map(item).collect::<Vec<_>>().join(",");
    let pages = |count: usize| many(count, &|rank| format!(r#"{{"id":"p{rank}"}}"#));
    let listed = |count: usize| refused(&format!(r#"{{"pages":[{}]}}"#, pages(count)));
    assert_eq!(listed(MAX_PAGES), "");
    assert_eq!(listed(MAX_PAGES + 1), "FMT-015");
    let named = |count: usize| {
        refused(&format!(
            r#"{{"pages":[{{"id":"p","name":"{}"}}]}}"#,
            "é".repeat(count)
        ))
    };
    assert_eq!(named(MAX_PAGE_NAME), "");
    assert_eq!(named(MAX_PAGE_NAME + 1), "MDL-016");

    let others = |what: &str| {
        many(MAX_PAGES - 1, &|rank| {
            format!(r#"{{"page":"p{}"{what}}}"#, rank + 1)
        })
    };
    let places = others(r#","at":[0,0]"#);
    let spread = |count: usize| {
        let one = |rank: usize| format!(r#"{{"id":"d{rank}","kind":"","at":[0,0],"elsewhere":[{places}]}}"#);
        refused(&format!(
            r#"{{"pages":[{}],"devices":[{}]}}"#,
            pages(MAX_PAGES),
            many(count, &one)
        ))
    };
    assert_eq!(spread(MAX_PRESENCES / MAX_PAGES), "");
    assert_eq!(spread(MAX_PRESENCES / MAX_PAGES + 1), "MDL-010");
    let traced = |count: usize, what: &str| {
        let traces = others(what);
        let one = |rank: usize| format!(r#"{{"id":"l{rank}","a":["d"],"b":["d"],"elsewhere":[{traces}]}}"#);
        let devices = format!(r#"{{"id":"d","kind":"","at":[0,0],"elsewhere":[{places}]}}"#);
        open_text(&format!(
            r#"{{"pages":[{}],"devices":[{devices}],"links":[{}]}}"#,
            pages(MAX_PAGES),
            many(count, &one)
        ))
    };
    let full = MAX_TRACES / (MAX_PAGES - 1);
    let over = |result: Result<Opened, FormatError>| match result {
        Err(FormatError::Model(error)) => error,
        other => panic!("{:?}", code(other)),
    };
    assert_eq!(code(traced(full, r#","bend":1"#)), "");
    assert_eq!(
        over(traced(full + 1, r#","bend":1"#)),
        ModelError::TooMany(Counted::Traces)
    );
    let points = format!(r#","points":[{}]"#, many(MAX_WAYPOINTS, &|_| "[0,0]".to_owned()));
    assert_eq!(over(traced(16, &points)), ModelError::TooMany(Counted::Waypoints));

    // Les routes d'autres pages ne sont qu'un souvenir : au-delà, elles s'oublient, et le fichier s'ouvre et se réécrit.
    let opened = traced(full + 1, r#","route":["verticalZ",0,0,0]"#).unwrap();
    assert_eq!(opened.routes.len(), MAX_TRACES);
    assert_eq!(kyf_format::read(&rewrite(&opened)).unwrap(), said(&opened));
    let mut more = opened.routes.clone();
    for link in opened.document.links() {
        let route = *opened.routes.iter().next().unwrap().2;
        (1..MAX_PAGES).for_each(|page| more.set(page, link.id.clone(), route));
    }
    let bytes = save(&opened.document, &opened.kept, &more);
    assert!(text_of(&bytes).len() <= opened.document.size());
    assert_eq!(kyf_format::read(&bytes).unwrap().routes.len(), MAX_TRACES);
}

/// Ce qui entoure un champ inconnu d'une autre page compte avec lui : le fichier se réécrit toujours sous sa borne.
#[test]
fn l_inconnu_de_beaucoup_de_pages_a_sa_borne() {
    let opened = |count: usize| {
        let page = |rank: usize| format!(r#"{{"id":"{rank:x<64}"}}"#);
        let trace = |rank: usize| format!(r#"{{"page":"{rank:x<64}","x":0}}"#);
        let pages: Vec<String> = (0..MAX_PAGES).map(page).collect();
        let traces: Vec<String> = (1..MAX_PAGES).map(trace).collect();
        let link = |rank: usize| {
            format!(
                r#"{{"id":"l{rank}","a":["d"],"b":["d"],"elsewhere":[{}]}}"#,
                traces.join(",")
            )
        };
        let links: Vec<String> = (0..count).map(link).collect();
        let text = format!(
            r#"{{"pages":[{}],"devices":[{{"id":"d","kind":"","at":[0,0]}}],"links":[{}]}}"#,
            pages.join(","),
            links.join(",")
        );
        open_text(&text).unwrap()
    };
    let some = opened(300);
    assert_eq!(some.access, Access::Write);
    let written = text_of(&rewrite(&some)).len();
    assert!(written <= some.document.size() + MAX_KEPT, "{written}");
    assert_eq!(opened(500).access, Access::TooMuchUnknown);
}

#[test]
fn passer_d_un_schema_a_l_autre_s_annule_au_bit_pres() {
    let kept = Kept::default();
    for seed in 0..1_000 {
        let (before, routes) = random::document(seed);
        let (after, _) = random::document(seed + 10_000);
        let patch = before.changes_to(&after);
        let there = before.apply(&patch).unwrap();
        assert_eq!(there, after, "graine {seed}");
        assert_eq!(there.size(), after.size());
        let back = there.apply(&patch.reversed()).unwrap();
        assert!(
            save(&back, &kept, &routes) == save(&before, &kept, &routes),
            "graine {seed}"
        );
    }
}

/// Chaque page, projetée, est un schéma ordinaire : il s'enregistre seul.
#[test]
fn chaque_page_s_enregistre_seule() {
    for seed in 0..500 {
        let (document, _) = random::document(seed);
        let document = std::sync::Arc::new(document);
        for page in 0..document.page_count() {
            let shown = document.on_page(page);
            let bytes = save(&shown, &Kept::default(), &Routes::new());
            let opened = kyf_format::read(&bytes).unwrap();
            if shown.beyond().is_none() {
                assert_eq!(opened.document, *shown, "graine {seed}, page {page}");
            }
            // Ses renvois ne s'écrivent pas : ils se déduisent des autres pages.
            let again = save(&opened.document, &Kept::default(), &Routes::new());
            assert!(again == bytes, "graine {seed}, page {page}");
            assert!(shown.size() <= document.size());
            let drawn = document.links().iter().filter(|link| document.shows(link, page));
            assert_eq!(shown.links().len(), drawn.count(), "graine {seed}, page {page}");
        }
    }
    // Un manifeste qui demande les pages, pour un schéma qui n'en a qu'une : rien ne l'interdit.
    let opened = kyf_format::read(&file(PAGED, "{}", &[])).unwrap();
    assert_eq!(opened.access, Access::Write);
}
