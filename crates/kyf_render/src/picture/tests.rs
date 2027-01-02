use super::*;
use kyf_scene::area::AreaFrame;
use kyf_scene::font::Face;
use kyf_scene::label::{Label, Line, NAME_SIZE, Owner, Side};
use kyf_scene::path::Path;
use kyf_scene::{Item, NAMES_FROM, Shape, Stroke};
use std::cell::Cell;

/// Un câble et un nom, loin de l'origine. `far` : la longueur du câble.
fn scene(far: f64) -> Scene {
    let stroke = Stroke {
        token: Token::Fiber,
        width: 3.0,
        dash: None,
    };
    let path = Path::line(&[Point::new(-500.0, 700.0), Point::new(far - 500.0, 1_000.0)]).unwrap();
    let line = Line::new("SW-Étage", Face::Strong, NAME_SIZE, Token::Text);
    let label = Label::beside(
        Owner::Device,
        Point::new(-500.0, 700.0),
        Side::Left,
        4.0,
        vec![line].into(),
        NAMES_FROM,
    );
    Scene {
        items: vec![
            Item::path("a".into(), path, stroke),
            Item::label("b".into(), label),
        ],
        ..Scene::default()
    }
}

fn never() -> bool {
    false
}

fn picture(scene: &Scene, ground: Ground) -> Picture<'_> {
    Picture::new(scene, Theme::Light, ground).unwrap()
}

/// Les morceaux d'un PNG : leur nom, dans l'ordre.
fn chunks(png: &[u8]) -> Vec<String> {
    let mut all = Vec::new();
    let mut at = 8;
    while at < png.len() {
        let size = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        all.push(String::from_utf8_lossy(&png[at + 4..at + 8]).into_owned());
        at += size + 12;
    }
    all.dedup();
    all
}

#[test]
fn rien_ne_touche_le_bord_et_le_transparent_l_est() {
    let scene = scene(900.0);
    for density in [0.3, 1.0, 2.0] {
        let shot = picture(&scene, Ground::Nothing)
            .ink(&never)
            .unwrap()
            .pixels(density, &never)
            .unwrap();
        let (width, height) = (shot.size.0 as usize, shot.size.1 as usize);
        let is_drawn = |x: usize, y: usize| shot.values[(y * width + x) * 4 + 3] > 0;
        assert!((0..width).all(|x| !is_drawn(x, 0) && !is_drawn(x, height - 1)));
        assert!((0..height).all(|y| !is_drawn(0, y) && !is_drawn(width - 1, y)));
        // La marge est régulière : l'encre commence juste après, de chaque côté.
        let margin = (24.0 * density) as usize;
        let edge = |mut xs: Box<dyn Iterator<Item = usize>>| {
            xs.position(|x| (0..height).any(|y| is_drawn(x, y))).unwrap()
        };
        let (left, right) = (edge(Box::new(0..width)), edge(Box::new((0..width).rev())));
        for side in [left, right] {
            assert!(
                side + 1 >= margin && side <= margin + 6,
                "{density} : {side} pour {margin}"
            );
        }
    }
}

#[test]
fn les_bandes_font_la_meme_image_qu_un_seul_morceau() {
    let scene = scene(900.0);
    let ink = picture(&scene, Ground::Plan).ink(&never).unwrap();
    let size = ink.size(3.0);
    assert!(size.1 > BAND * 2, "{size:?}");
    let whole = ink.band(size, (0, size.1), &AtomicBool::new(false)).unwrap();
    let shot = ink.pixels(3.0, &never).unwrap();
    assert_eq!(shot.size, size);
    // Le lissage d'un bord oblique s'arrondit parfois autrement : quelques pixels, d'une nuance qui ne se voit pas.
    let gaps = shot.values.chunks(4).zip(whole.data().chunks(4));
    let gaps = gaps.map(|(one, other)| one.iter().zip(other).map(|(a, b)| a.abs_diff(*b)).max());
    let gaps: Vec<u8> = gaps.flatten().filter(|gap| *gap > 1).collect();
    assert!(gaps.len() < 12 && gaps.iter().all(|gap| *gap <= 40), "{gaps:?}");
}

#[test]
fn le_png_se_relit_et_n_a_que_ses_pixels() {
    let scene = scene(900.0);
    for (ground, color) in [
        (Ground::Plan, png::ColorType::Rgb),
        (Ground::Nothing, png::ColorType::Rgba),
    ] {
        let picture = picture(&scene, ground);
        let ink = picture.ink(&never).unwrap();
        let bytes = ink.png(2.0, &never).unwrap();
        assert_eq!(chunks(&bytes), ["IHDR", "IDAT", "IEND"]);
        assert_eq!(bytes, ink.png(2.0, &never).unwrap());
        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let (width, height) = picture.size();
        assert_eq!(
            (reader.info().width, reader.info().height),
            (width * 2, height * 2)
        );
        assert_eq!(reader.info().color_type, color);
        let mut values = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut values).unwrap();
        let shot = ink.pixels(2.0, &never).unwrap();
        // Un pixel opaque a la même couleur dans le fichier et dans l'aperçu.
        let step = values.len() / (shot.values.len() / 4);
        let mut soft = 0;
        for (file, shown) in values.chunks(step).zip(shot.values.chunks(4)) {
            assert!(shown[3] != 255 || file[..3] == shown[..3]);
            assert!(step == 3 || file[3] == shown[3]);
            // Un bord à moitié là garde sa vraie couleur : c'est l'opacité qui l'éclaircit.
            if (64..192).contains(&shown[3]) {
                soft += 1;
                assert!(file[0] > shown[0] || shown[0] == 0, "{file:?} {shown:?}");
            }
        }
        assert_eq!(soft > 0, step == 4);
    }
}

/// La densité ne change que le nombre de pixels : les mêmes textes, à la même place.
#[test]
fn la_densite_n_est_pas_un_zoom() {
    let scene = scene(900.0);
    let picture = picture(&scene, Ground::Plan);
    let (small, large) = (picture.ink(&never).unwrap(), picture.ink(&|| false).unwrap());
    let (small, large) = (
        small.pixels(1.0, &never).unwrap(),
        large.pixels(2.0, &never).unwrap(),
    );
    assert_eq!((small.size.0 * 2, small.size.1 * 2), large.size);
    // Chaque pixel du petit est la moyenne des quatre du grand, au lissage près.
    let at = |shot: &Pixels, x: u32, y: u32| i32::from(shot.values[((y * shot.size.0 + x) * 4 + 1) as usize]);
    let mut far = 0;
    for y in 0..small.size.1 {
        for x in 0..small.size.0 {
            let four =
                [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| at(&large, x * 2 + right, y * 2 + down));
            far += u32::from((four.iter().sum::<i32>() / 4 - at(&small, x, y)).abs() > 60);
        }
    }
    assert!(far < 20, "{far}");
}

#[test]
fn trop_grand_ou_arrete_ne_reserve_rien() {
    let scene = scene(60_000.0);
    let ink = picture(&scene, Ground::Plan).ink(&never).unwrap();
    // La taille se regarde en premier : sans cela, ce dessin de sept milliards de pixels s'arrêterait seulement parce qu'on le demande.
    assert!(matches!(ink.png(20.0, &|| true), Err(RenderError::Size)));
    assert!(matches!(ink.pixels(1.0, &|| true), Err(RenderError::Stopped)));
    // Et en chemin, entre deux bandes.
    let is_asked = Cell::new(0);
    let stops = || {
        is_asked.set(is_asked.get() + 1);
        is_asked.get() > 1
    };
    let tall = Scene {
        items: scene.items.iter().map(turned).collect(),
        ..Scene::default()
    };
    let ink = picture(&tall, Ground::Plan).ink(&never).unwrap();
    assert!(matches!(ink.png(1.0, &stops), Err(RenderError::Stopped)));
    assert_eq!(is_asked.get(), 2);
}

/// Des centaines de zones l'une dans l'autre se dessinent longtemps : l'arrêt n'attend pas la fin des bandes en cours.
#[test]
fn des_zones_imbriquees_s_arretent_en_plein_dessin() {
    let frame = |rank: u32| AreaFrame {
        rect: Rect::square(Point::default(), 800.0 + f64::from(rank)),
        rounded: false,
        token: Token::VlanViolet,
    };
    let frames = (0..1_000).map(|rank| Item::area("z".into(), frame(rank)));
    let scene = Scene {
        items: frames.collect(),
        ..Scene::default()
    };
    let ink = picture(&scene, Ground::Plan).ink(&never).unwrap();
    let is_asked = Cell::new(0);
    let stops = || {
        is_asked.set(is_asked.get() + 1);
        is_asked.get() > 1
    };
    // Une seule fournée de bandes : sans la question posée en chemin, l'image irait au bout.
    assert!(ink.size(0.25).1 <= 2 * BAND);
    assert!(matches!(ink.png(0.25, &stops), Err(RenderError::Stopped)));
    assert_eq!(is_asked.get(), 2);
}

/// Un long câble debout.
fn turned(item: &Item) -> Item {
    let Shape::Path { stroke, .. } = &item.shape else {
        return item.clone();
    };
    let path = Path::line(&[Point::default(), Point::new(10.0, 20_000.0)]).unwrap();
    Item::path("a".into(), path, *stroke)
}

#[test]
fn un_plan_vide_n_a_pas_d_image() {
    assert!(
        Picture::new(
            &Scene {
                items: Vec::new(),
                ..Scene::default()
            },
            Theme::Dark,
            Ground::Plan
        )
        .is_none()
    );
}

#[test]
fn le_svg_dit_son_fond_et_la_largeur_de_ses_textes() {
    let scene = scene(900.0);
    let (plain, clear) = (
        picture(&scene, Ground::Plan).svg(),
        picture(&scene, Ground::Nothing).svg(),
    );
    let (width, height) = picture(&scene, Ground::Plan).size();
    let ground = format!("<rect width=\"{width}\" height=\"{height}\"");
    assert!(plain.contains(&ground) && !clear.contains(&ground));
    assert!(clear.contains("textLength=\"") && clear.contains(">SW-Étage</text>"));
    assert!(clear.contains("@font-face"));
}

/// Lue en morceaux, une image a les mêmes pixels : le fond ne recouvre rien. Et la lecture s'arrête entre deux.
#[test]
fn une_image_lue_en_morceaux_est_la_meme() {
    let scene = scene(900.0);
    for ground in [Ground::Plan, Ground::Nothing] {
        let picture = picture(&scene, ground);
        let pixels = |most: usize| {
            let ink = picture.cut(most, &|| false).unwrap();
            (ink.trees.len(), ink.pixels(1.0, &|| false).unwrap())
        };
        let ((one, whole), (many, parts)) = (pixels(1_000), pixels(1));
        assert!(one == 1 && many > 2, "{one} {many}");
        assert!(whole == parts);
        assert!(matches!(picture.cut(1, &|| true), Err(RenderError::Stopped)));
    }
}
