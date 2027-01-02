mod areas;
mod notes;

use super::*;
use kyf_scene::exit::{ARROW_FROM, Exit, FULL_FROM, SHORT_FROM};
use kyf_scene::font::{self, Face};
use kyf_scene::label::{Label, Line, NAME_SIZE, Owner, Side, TEXT_SIZE};
use kyf_scene::path::{Ellipse, Path};
use kyf_scene::sign::{Mark, Sign};
use kyf_scene::{Item, NAMES_FROM, Point, Rect, Shape, Stroke, Token};
use resvg::tiny_skia::Pixmap;

mod relations;

const SIZE: (u32, u32) = (400, 200);

fn view(zoom: f64) -> View {
    View {
        zoom,
        origin: Point::default(),
    }
}

fn item(shape: Shape) -> Item {
    Item {
        object: "a".into(),
        bounds: Rect::from_points(Point::default(), Point::new(400.0, 200.0)),
        shape,
    }
}

fn line(token: Token, y: f64, width: f64) -> Item {
    item(Shape::Path {
        path: Path::line(&[Point::new(0.0, y), Point::new(400.0, y)]).unwrap(),
        stroke: Stroke {
            token,
            width,
            dash: None,
        },
    })
}

/// Un nom centré à cette hauteur, au milieu de l'image.
fn label(text: &str, y: f64) -> Item {
    lines(
        &[(text, Face::Strong, NAME_SIZE)],
        Side::Center,
        Point::new(200.0, y),
    )
}

fn lines(lines: &[(&str, Face, f64)], side: Side, anchor: Point) -> Item {
    let lines = lines
        .iter()
        .map(|(text, face, size)| Line::new(text, *face, *size, Token::Text));
    let label = Label::beside(Owner::Device, anchor, side, 0.0, lines.collect(), NAMES_FROM);
    Item::label("a".into(), label)
}

fn pixels(scene: &Scene, view: &View, theme: Theme) -> Pixmap {
    Pixmap::decode_png(&to_png(scene, view, SIZE, theme).unwrap()).unwrap()
}

fn pixel(image: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let color = image.pixel(x, y).unwrap();
    [color.red(), color.green(), color.blue()]
}

#[test]
fn aucun_cable_ne_traverse_un_nom() {
    for theme in [Theme::Light, Theme::Dark] {
        let plan = theme.color(Token::Plan);
        let fiber = theme.color(Token::Fiber);
        // Sans le nom, le câble est là ; avec le nom, il s'arrête à son fond et repart après.
        let bare = pixels(
            &Scene {
                items: vec![line(Token::Fiber, 110.0, 6.0)],
                ..Scene::default()
            },
            &view(1.0),
            theme,
        );
        assert_eq!(pixel(&bare, 200, 110), fiber);
        let named = Scene {
            items: vec![line(Token::Fiber, 110.0, 6.0), label("i i i i i", 110.0)],
            ..Scene::default()
        };
        let image = pixels(&named, &view(1.0), theme);
        assert_eq!(pixel(&image, 20, 110), fiber);
        let half = (font::width(Face::Strong, "i i i i i") * NAME_SIZE / 2.0) as u32;
        for x in 200 - half..200 + half {
            for y in 104..116 {
                let [red, green, blue] = pixel(&image, x, y);
                // Entre le fond et l'encre, tout est gris : le moindre reste de câble serait orangé.
                assert!(red == green && green == blue, "{theme:?} {x} {y}");
            }
        }
        assert_eq!(pixel(&image, 200 - half - 1, 110), plan);
    }
}

#[test]
fn un_nom_s_ecrit_avec_la_police_livree() {
    let scene = Scene {
        items: vec![label("SW-Étage-1", 100.0)],
        ..Scene::default()
    };
    let image = pixels(&scene, &view(1.0), Theme::Light);
    let ink = (0..SIZE.0)
        .flat_map(|x| (0..SIZE.1).map(move |y| (x, y)))
        .filter(|(x, y)| pixel(&image, *x, *y)[0] < 128)
        .map(|(x, _)| x);
    let (first, last) = ink.fold((u32::MAX, 0), |(first, last), x| (first.min(x), last.max(x)));
    // La largeur dessinée est celle qui a été mesurée pour le fond, moins les blancs des deux lettres du bord.
    let measured = font::width(Face::Strong, "SW-Étage-1") * NAME_SIZE;
    let drawn = f64::from(last - first);
    assert!(
        drawn <= measured && drawn > measured - 5.0,
        "{drawn} au lieu de {measured}"
    );
}

#[test]
fn les_noms_disparaissent_sous_le_seuil() {
    let scene = Scene {
        items: vec![label("PC-1", 100.0)],
        ..Scene::default()
    };
    let svg = |zoom| to_svg(&scene, &view(zoom), SIZE, Theme::Light);
    assert!(!svg(NAMES_FROM - 0.01).contains("<text"));
    assert!(svg(NAMES_FROM).contains("font-size=\"12\""));
    assert!(svg(2.0).contains("font-size=\"19.5\""));
}

#[test]
fn chaque_ligne_a_sa_police_et_son_bord() {
    let block = [
        ("SW-Core", Face::Strong, NAME_SIZE),
        ("10.0.99.1/24", Face::Mono, TEXT_SIZE),
    ];
    // L'encre de chaque ligne : ses deux bords.
    let ink = |side| {
        let scene = Scene {
            items: vec![lines(&block, side, Point::new(200.0, 100.0))],
            ..Scene::default()
        };
        let image = pixels(&scene, &view(1.0), Theme::Light);
        // L'image est coupée entre les deux lignes d'écriture : la première est quatre pixels au-dessus de l'ancre.
        [(80, 97), (99, 120)].map(|(top, bottom)| {
            let dark = (0..SIZE.0).filter(|x| (top..bottom).any(|y| pixel(&image, *x, y)[0] < 128));
            dark.fold((u32::MAX, 0), |(first, last), x| (first.min(x), last.max(x)))
        })
    };
    let [(name, _), (address, end)] = ink(Side::Right);
    // Rangées à gauche, à huit pixels de l'ancre, à la chasse de chaque lettre près.
    assert!(
        (208..=211).contains(&name) && (208..=211).contains(&address),
        "{name} {address}"
    );
    let width = font::width(Face::Mono, "10.0.99.1/24") * TEXT_SIZE;
    assert!(
        (f64::from(end - address) - width).abs() < 4.0,
        "{address} à {end} pour {width}"
    );
    let [(_, name), (_, address)] = ink(Side::Left);
    assert!(
        (188..=192).contains(&name) && (188..=192).contains(&address),
        "{name} {address}"
    );
}

#[test]
fn seules_les_polices_employees_sont_jointes() {
    let count = |items: Vec<Item>| {
        let svg = to_svg(
            &Scene {
                items,
                ..Scene::default()
            },
            &view(1.0),
            SIZE,
            Theme::Light,
        );
        svg.matches("@font-face").count()
    };
    assert_eq!(count(vec![line(Token::Copper, 100.0, 2.0)]), 0);
    assert_eq!(count(vec![label("SW-1", 100.0)]), 1);
    let address = lines(
        &[("10.0.0.1", Face::Mono, TEXT_SIZE)],
        Side::Below,
        Point::new(200.0, 20.0),
    );
    assert_eq!(count(vec![label("SW-1", 100.0), address]), 2);
}

#[test]
fn un_trait_fait_au_moins_un_pixel() {
    let scene = Scene {
        items: vec![line(Token::Copper, 100.0, 2.0)],
        ..Scene::default()
    };
    assert!(to_svg(&scene, &view(0.05), SIZE, Theme::Light).contains("stroke-width=\"1\""));
    assert!(to_svg(&scene, &view(1.0), SIZE, Theme::Light).contains("stroke-width=\"2\""));
}

/// Un câble à angle qui en enjambe un autre, et l'ellipse d'un agrégat.
fn detailed() -> Scene {
    let stroke = Stroke {
        token: Token::Copper,
        width: 2.0,
        dash: None,
    };
    let mut path = Path::new(Point::new(20.0, 40.0));
    path.bridge(Point::new(120.0, 40.0), 6.0);
    path.corner(
        Point::new(292.0, 40.0),
        Point::new(300.0, 40.0),
        Point::new(300.0, 48.0),
    );
    path.line_to(Point::new(300.0, 180.0));
    let ring = Ellipse {
        center: Point::new(300.0, 120.0),
        radii: (20.0, 5.0),
        angle: 0.0,
    };
    Scene {
        items: vec![
            Item::path("a".into(), path, stroke),
            Item::ring("a".into(), ring, stroke),
        ],
        ..Scene::default()
    }
}

#[test]
fn les_coins_les_ponts_et_les_ellipses_disparaissent_de_loin() {
    let marks = |zoom| {
        let svg = to_svg(&detailed(), &view(zoom), SIZE, Theme::Light);
        // Les commandes du seul chemin, sans la police.
        let path = svg
            .split(" d=\"M")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned();
        (path.contains('A'), path.contains('Q'), svg.contains("<ellipse"))
    };
    assert_eq!(marks(1.0), (true, true, true));
    assert_eq!(marks(1.3), (true, true, true));
    assert_eq!(marks(0.2), (false, true, false));
    assert_eq!(marks(0.05), (false, false, false));
}

#[test]
fn un_pont_passe_au_dessus_du_croisement() {
    let image = pixels(&detailed(), &view(1.0), Theme::Light);
    let ink = Theme::Light.color(Token::Copper);
    // Le trait est là de part et d'autre, pas sous le pont.
    assert_eq!(pixel(&image, 100, 40), ink);
    assert_eq!(pixel(&image, 140, 40), ink);
    assert_eq!(pixel(&image, 120, 40), [255; 3]);
    assert_eq!(pixel(&image, 120, 34), ink);
    // Le coin est arrondi.
    assert_eq!(pixel(&image, 300, 40), [255; 3]);
}

#[test]
fn les_tirets_sont_ecrits_tant_qu_ils_se_voient() {
    let mut dashed = line(Token::Fiber, 100.0, 3.5);
    let Shape::Path { stroke, .. } = &mut dashed.shape else {
        panic!("un tracé");
    };
    stroke.dash = Some([14.0, 3.0, 14.0, 3.0]);
    let scene = Scene {
        items: vec![dashed],
        ..Scene::default()
    };
    let svg = |zoom| to_svg(&scene, &view(zoom), SIZE, Theme::Light);
    let dashes = |zoom| {
        let svg = svg(zoom);
        let data = svg.split(" d=\"").nth(1).unwrap().split('"').next().unwrap();
        data.matches('M').count()
    };
    // Le câble a 400 unités de long, un tiret toutes les 17.
    assert_eq!((dashes(1.0), dashes(0.3)), (24, 1));
    // Des bouts ronds boucheraient ces vides. Devenu continu, le trait retrouve ses bouts ronds.
    assert!(svg(1.0).contains("stroke-linecap=\"butt\""));
    assert!(!svg(0.3).contains("stroke-linecap=\"butt\""));
}

/// Le SVG a exactement les morceaux que rend `Path::dashes`, comme l'écran.
#[test]
fn les_tirets_du_svg_sont_ceux_de_la_scene_et_ne_coupent_pas_un_pont() {
    let mut scene = detailed();
    scene.items.truncate(1);
    let Shape::Path { path, stroke } = &mut scene.items[0].shape else {
        panic!("un tracé");
    };
    stroke.dash = Some([6.0, 4.0, 6.0, 4.0]);
    let (path, stroke) = (path.clone(), *stroke);
    for zoom in [0.7, 1.0, 2.5] {
        let view = view(zoom);
        let screen = Rect::from_points(Point::default(), Point::new(f64::from(SIZE.0), f64::from(SIZE.1)));
        let mut starts = Vec::new();
        path.dashes(
            &view.pen(stroke.width),
            &view.dash(&stroke).unwrap(),
            &screen,
            |start, _| {
                starts.push(start);
            },
        );
        let svg = to_svg(&scene, &view, SIZE, Theme::Light);
        assert!(!svg.contains("dasharray"));
        let data = svg.split(" d=\"").nth(1).unwrap().split('"').next().unwrap();
        let written: Vec<Vec<f64>> = data
            .split('M')
            .skip(1)
            .map(|piece| piece.split('L').next().unwrap())
            .map(|start| start.split(',').map(|one| one.parse().unwrap()).collect())
            .collect();
        assert_eq!(written.len(), starts.len());
        for (written, start) in written.iter().zip(&starts) {
            assert!((written[0] - start.x).abs() < 0.01 && (written[1] - start.y).abs() < 0.01);
        }
        // Le pont suit une droite, et une droite le suit : le même morceau.
        let piece = data.split('M').find(|piece| piece.contains('A')).unwrap();
        let commands: String = piece.chars().filter(char::is_ascii_uppercase).collect();
        assert!(commands.contains("LAL"), "{commands}");
    }
}

#[test]
fn ce_qui_est_hors_de_la_vue_n_est_pas_ecrit() {
    let scene = Scene {
        items: vec![label("PC-1", 900.0)],
        ..Scene::default()
    };
    assert!(!to_svg(&scene, &view(1.0), SIZE, Theme::Light).contains("<text"));
}

#[test]
fn un_nom_ne_peut_pas_ajouter_de_balise() {
    let scene = Scene {
        items: vec![label("</text><script>a&b\u{0}\u{ffff}", 100.0)],
        ..Scene::default()
    };
    let svg = to_svg(&scene, &view(1.0), SIZE, Theme::Light);
    assert!(svg.contains("&lt;/text&gt;&lt;script&gt;a&amp;b  </text>"));
    assert!(to_png(&scene, &view(1.0), SIZE, Theme::Light).is_ok());
}

/// « 10.0.0.1 » écrit après un signe qui inverse se lirait à l'envers, et entraînerait les textes voisins.
#[test]
fn un_svg_n_a_pas_de_signe_qui_inverse_le_sens() {
    let signs = ('\u{202a}'..='\u{202e}').chain('\u{2066}'..='\u{2069}');
    let name: String = signs.clone().flat_map(|sign| ['a', sign]).collect();
    let scene = Scene {
        items: vec![label(&name, 100.0)],
        ..Scene::default()
    };
    let svg = to_svg(&scene, &view(1.0), SIZE, Theme::Light);
    assert!(svg.contains(">aaaaaaaaa</text>"));
    assert!(signs.clone().all(|sign| !svg.contains(sign)));
}

#[test]
fn chaque_dessin_du_catalogue_laisse_une_trace() {
    for theme in [Theme::Light, Theme::Dark] {
        for device in kyf_catalog::all() {
            let scene = Scene {
                items: vec![item(Shape::Icon {
                    kind: device.key.into(),
                    rect: Rect::square(Point::new(200.0, 100.0), 64.0),
                    mark: None,
                })],
                ..Scene::default()
            };
            let image = pixels(&scene, &view(1.0), theme);
            let plan = theme.color(Token::Plan);
            let drawn = (168..232)
                .flat_map(|x| (68..132).map(move |y| (x, y)))
                .filter(|(x, y)| pixel(&image, *x, *y) != plan)
                .count();
            assert!(drawn > 400, "{} : {drawn} pixels", device.key);
        }
    }
}

/// Le statut se voit aussi dans une image, dans chaque thème ; un équipement pâle cache encore le câble derrière lui.
#[test]
fn une_image_montre_les_statuts() {
    let rect = Rect::square(Point::new(200.0, 100.0), 56.0);
    let with = |sign: Option<Sign>, under: bool| Scene {
        items: under
            .then(|| line(Token::Wan, 100.0, 4.0))
            .into_iter()
            .chain([item(Shape::Icon {
                kind: "serveur".into(),
                rect,
                mark: sign.map(|sign| Mark { sign, body: rect }),
            })])
            .collect(),
        ..Scene::default()
    };
    for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
        let plain = pixels(&with(None, false), &view(1.0), theme);
        let [planned, repair, down] =
            Sign::ALL.map(|sign| pixels(&with(Some(sign), false), &view(1.0), theme));
        // Le cadre est loin du dessin, qui n'a pas changé.
        assert_eq!(pixel(&planned, 200, 100), pixel(&plain, 200, 100));
        let edge = (170..230).filter(|x| pixel(&planned, *x, 67) != theme.color(Token::Plan));
        assert!((20..50).contains(&edge.count()), "{theme:?}");
        // Le bord gauche de la pastille, hors de sa clé et de sa croix.
        assert_eq!(pixel(&repair, 217, 72), theme.color(Token::Warning), "{theme:?}");
        assert_eq!(pixel(&down, 217, 72), theme.color(Token::Alert), "{theme:?}");
        assert_ne!(pixel(&down, 200, 100), pixel(&plain, 200, 100), "{theme:?}");
        let over = pixels(&with(Some(Sign::Down), true), &view(1.0), theme);
        assert_eq!(pixel(&over, 200, 100), pixel(&down, 200, 100), "{theme:?}");
        // De trop loin, rien ne se voit plus.
        let far = |sign| to_svg(&with(sign, false), &view(0.33), SIZE, theme);
        assert!(Sign::ALL.into_iter().all(|sign| far(Some(sign)) == far(None)));
    }
}

/// Hors service et hors du VLAN suivi : chaque pâleur a son dessin, la plus forte l'emporte, et le signe pâlit comme un nom.
#[test]
fn hors_service_et_hors_du_vlan_suivi_sont_deux_dessins() {
    let down = |x: f64| {
        let rect = Rect::square(Point::new(x, 100.0), 56.0);
        item(Shape::Icon {
            kind: "serveur".into(),
            rect,
            mark: Some(Mark {
                sign: Sign::Down,
                body: rect,
            }),
        })
    };
    let scene = Scene {
        items: vec![down(100.0), down(300.0)],
        ..Scene::default()
    };
    for theme in [Theme::Light, Theme::Dark, Theme::Contrast] {
        let look = crate::svg::Look::of(theme, false);
        let svg = crate::svg::write(&scene, &view(1.0), SIZE, look, &[false, true]);
        for name in ["serveur-hors-service", "serveur-pale"] {
            for (text, count) in [
                (format!("<g id=\"{name}\">"), 1),
                (format!("href=\"#{name}\""), 1),
            ] {
                assert_eq!(svg.matches(&text).count(), count, "{theme:?} {text}");
            }
        }
        let alert = theme.color(Token::Alert);
        let kept = kyf_scene::pale::name(theme);
        for color in [alert, kyf_scene::pale::mix(theme, alert, kept)] {
            let [red, green, blue] = color;
            let fill = format!("fill=\"#{red:02x}{green:02x}{blue:02x}\"");
            assert!(svg.contains(&fill), "{theme:?} {fill}");
        }
    }
}

#[test]
fn la_couleur_d_un_petit_dessin_se_distingue_du_plan() {
    for device in kyf_catalog::all() {
        for theme in [Theme::Light, Theme::Dark] {
            let contrast = kyf_scene::theme::contrast(device.color, theme.color(Token::Plan));
            assert!(contrast >= 1.8, "{} {theme:?} : {contrast:.2}", device.key);
        }
    }
}

#[test]
fn une_taille_nulle_ou_demesuree_est_refusee() {
    for size in [(0, 10), (10, 0), (u32::MAX, u32::MAX)] {
        let error = to_png(&Scene::default(), &view(1.0), size, Theme::Light).unwrap_err();
        assert_eq!(error.code(), "RND-001");
    }
}

#[test]
fn la_meme_scene_donne_les_memes_octets() {
    let scene = Scene {
        items: vec![line(Token::Wan, 50.0, 2.0), label("PC-1", 100.0)],
        ..Scene::default()
    };
    let png = || to_png(&scene, &view(0.8), SIZE, Theme::Dark).unwrap();
    assert_eq!(png(), png());
}

#[test]
fn de_loin_l_image_montre_des_carres_comme_l_ecran() {
    let device = kyf_catalog::find_or_generic("switch");
    let scene = Scene {
        items: vec![item(Shape::Icon {
            kind: device.key.into(),
            rect: Rect::square(Point::new(1000.0, 500.0), 64.0),
            mark: None,
        })],
        ..Scene::default()
    };
    assert!(to_svg(&scene, &view(0.25), SIZE, Theme::Light).contains("<use"));
    for zoom in [0.24, 0.02] {
        assert!(!to_svg(&scene, &view(zoom), SIZE, Theme::Light).contains("<use"));
        let image = pixels(&scene, &view(zoom), Theme::Light);
        let flat = (0..SIZE.0)
            .flat_map(|x| (0..SIZE.1).map(move |y| (x, y)))
            .filter(|(x, y)| pixel(&image, *x, *y) == device.color)
            .count();
        assert!(flat >= 1, "{zoom} : {flat}");
    }
}

/// Un renvoi est dans le fichier et dans l'image, avec son cadre et ses textes, sans sa flèche.
#[test]
fn un_renvoi_s_exporte_sans_fleche() {
    let written = |text, face, size| Line::new(text, face, size, Token::Text);
    let exit = Exit {
        from: Point::new(200.0, 20.0),
        up: false,
        near: 24.0,
        length: 66.0,
        start: 0.0,
        turn: 40.0,
        shift: 0.0,
        aside: [0.0; 3],
        from_zoom: [ARROW_FROM, SHORT_FROM, FULL_FROM],
        stroke: Stroke {
            token: Token::Copper,
            width: 2.0,
            dash: None,
        },
        verb: written("vers", Face::Regular, 12.5),
        name: written("SW-Core", Face::Strong, 12.5),
        page: written("Étage 1", Face::Regular, 12.0),
        tag: None,
    };
    let frame = view(1.0).exit(&exit, false).frame.unwrap();
    let scene = Scene {
        items: vec![item(Shape::Exit(Box::new(exit)))],
        ..Scene::default()
    };
    for theme in [Theme::Light, Theme::Dark] {
        let svg = to_svg(&scene, &view(1.0), SIZE, theme);
        for text in ["vers", "SW-Core", "Étage 1"] {
            assert!(svg.contains(&format!(">{text}</text>")), "{text} {svg}");
        }
        // Le trait du câble, et rien d'autre que lui et le cadre : pas de flèche.
        assert_eq!(svg.matches("<path").count(), 1, "{svg}");
        let image = pixels(&scene, &view(1.0), theme);
        assert_eq!(pixel(&image, 199, 60), theme.color(Token::Copper));
        let edge = (frame.center().x as u32, frame.max.y as u32);
        let edge = (edge.1 - 1..=edge.1).any(|y| pixel(&image, edge.0, y) == theme.color(Token::Second));
        assert!(edge, "le bas du cadre : {frame:?}");
    }
}
