//! « Sous-réseaux », dans la fiche d'un VLAN (planche 2S, vue 7) : ce qui s'y tape, ce qui s'y annonce, et l'adressage qui suit.

use super::add::{letters, message};
use super::cable::{document, find, press, put, shown};
use super::modify::{click, focused};
use super::ports::key;
use super::properties::{retype, said, sized, undo, value};
use super::vlans::{SIZES, Way, field as name_field, one_step, open, panel, place, row, unfold, with_known};
use super::*;
use kyf_app::model::{Document, VlanDetails, VlanId, noted};

const PANEL: &str = "VLAN du schéma";
const ROWS: Role = Role::ListBoxOption;

fn field(own: u16) -> String {
    format!("Sous-réseaux du VLAN {own}")
}

fn subnets(window: &Window, own: u16) -> Vec<String> {
    let document = window.state().session().document();
    let vlan = document.vlans().iter().find(|vlan| vlan.number.number() == own);
    let details = vlan.and_then(|vlan| vlan.details.as_ref());
    details.map(|own| own.subnets.clone()).unwrap_or_default()
}

/// Ce document, où ces VLAN ont ces sous-réseaux, comme un fichier les apporte.
pub(crate) fn noting(document: &Document, all: &[(u16, &[&str])]) -> Document {
    let mut vlans = document.vlans().to_vec();
    for vlan in &mut vlans {
        let own = all.iter().find(|(number, _)| *number == vlan.number.number());
        if let Some((_, subnets)) = own {
            vlan.details = noted(VlanDetails {
                subnets: subnets.iter().map(|text| (*text).to_owned()).collect(),
                ..VlanDetails::default()
            });
        }
    }
    document.clone().with_vlans(vlans).unwrap()
}

/// Le siège, où les VLAN ont déjà ces sous-réseaux.
fn with_subnets(size: [f32; 2], all: &[(u16, &[&str])]) -> Window {
    let mut window = sized(size, Sample::Siege);
    with_known(&mut window);
    let next = noting(&document(&window), all);
    put(&mut window, next);
    window
}

/// La fiche du VLAN 20, le clavier dans son champ.
fn typing(size: [f32; 2], all: &[(u16, &[&str])]) -> Window {
    let mut window = with_subnets(size, all);
    open(&mut window);
    unfold(&mut window, 20);
    press(&mut window, Role::TextInput, &field(20));
    window
}

#[test]
fn il_est_sous_le_nom_et_s_ecrit_comme_lui() {
    let ways: [Way; 5] = [
        ("Entrée", |window| key(window, Key::Enter)),
        ("Tab", |window| key(window, Key::Tab)),
        ("une autre ligne", |window| {
            let name = row(window, 30);
            press(window, ROWS, &name);
        }),
        ("le plan", |window| {
            click(window, egui::pos2(300.0, 420.0), Modifiers::NONE);
            window.run();
        }),
        ("la croix", |window| {
            press(window, Role::Button, "Fermer les VLAN du schéma")
        }),
    ];
    for (way, leave) in ways {
        let mut window = typing([1280.0, 800.0], &[]);
        let at = |name: &str| find(&window, Role::TextInput, name).unwrap().rect();
        let (above, own) = (at(&name_field(20)), at(&field(20)));
        assert!(own.top() > above.bottom() && own.width() == above.width());
        assert!(shown(&window, "Sous-réseaux"));
        let before = document(&window);
        letters(&mut window, "10.0.20.0/24 ,2001:db8:20::/64,");
        assert_eq!(document(&window), before, "{way} : rien ne s'écrit en tapant");
        leave(&mut window);
        settle(&mut window);
        assert_eq!(
            subnets(&window, 20),
            ["10.0.20.0/24", "2001:db8:20::/64"],
            "{way}"
        );
        one_step(&mut window, &before);
        if way == "Entrée" {
            // Écrit, il se relit comme il est gardé.
            assert_eq!(value(&window, &field(20)), "10.0.20.0/24, 2001:db8:20::/64");
            assert_eq!(focused(&window), Some(field(20)));
            assert_eq!(said(&window, &field(20)), "", "rien à dire de ceux-là");
        }
    }
}

/// Un VLAN qu'un câble porte, et qui n'a pas de nom : on le déclare, on passe son nom, on écrit sa plage.
#[test]
fn au_clavier_seul_sans_nom() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut window = panel(size);
        let first = window.query_all_by_role(Role::Button);
        let names = first.filter_map(|node| node.accesskit_node().label());
        let name = names.filter(|name| name.starts_with("Déclarer le VLAN ")).min();
        let name = name.unwrap();
        let digits = name.trim_start_matches("Déclarer le VLAN ").split(',').next();
        let own: u16 = digits.unwrap().parse().unwrap();
        press(&mut window, Role::Button, &name);
        assert_eq!(focused(&window), Some(name_field(own)), "{size:?}");
        key(&mut window, Key::Tab);
        assert_eq!(focused(&window), Some(field(own)), "{size:?}");
        letters(&mut window, "10.9.0.0/16");
        key(&mut window, Key::Enter);
        assert_eq!(subnets(&window, own), ["10.9.0.0/16"], "{size:?}");
        window.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        window.run();
        assert_eq!(focused(&window), Some(name_field(own)), "{size:?}");
    }
}

#[test]
fn echap_puis_annuler_rendent_ce_qui_etait_ecrit() {
    let mut window = typing([1280.0, 800.0], &[(20, &["10.0.20.0/24"])]);
    let before = document(&window);
    letters(&mut window, ", 10.0.21.0/24");
    key(&mut window, Key::Escape);
    assert_eq!(value(&window, &field(20)), "10.0.20.0/24");
    assert_eq!(focused(&window), Some(field(20)));
    retype(&mut window, "10.0.22.0/24");
    key(&mut window, Key::Enter);
    assert_eq!(subnets(&window, 20), ["10.0.22.0/24"]);
    // Rien n'est tapé : Ctrl+Z est pour le schéma, et le champ suit.
    undo(&mut window);
    assert_eq!(document(&window), before);
    assert_eq!(value(&window, &field(20)), "10.0.20.0/24");
    // Vidé, le VLAN n'a plus de plage.
    press(&mut window, Role::TextInput, &field(20));
    retype(&mut window, "");
    key(&mut window, Key::Enter);
    assert!(subnets(&window, 20).is_empty());
    key(&mut window, Key::Escape);
    assert!(window.query_by_label(&field(20)).is_none(), "la fiche se replie");
}

/// Des lignes collées se séparent, qu'on les voie dans le champ ou qu'on le quitte aussitôt ; et une virgule entre parenthèses reste.
#[test]
fn des_lignes_collees_font_chacune_un_sous_reseau() {
    let wanted = ["10.0.20.0/24 (bureaux, wifi)", "10.0.21.0/24", "10.0.22.0/24"];
    let lines = "10.0.21.0/24\r\n10.0.22.0/24\r\n";
    for leaves in [false, true] {
        let mut window = typing([1280.0, 800.0], &[(20, &wanted[..1])]);
        let before = document(&window);
        key(&mut window, Key::End);
        window.event(Event::Paste(format!("\n{lines}")));
        if leaves {
            // Dans la même image que le collage.
            click(&mut window, egui::pos2(300.0, 420.0), Modifiers::NONE);
        } else {
            window.run();
            assert_eq!(
                value(&window, &field(20)),
                "10.0.20.0/24 (bureaux, wifi), 10.0.21.0/24, 10.0.22.0/24, "
            );
            key(&mut window, Key::Enter);
        }
        settle(&mut window);
        assert_eq!(subnets(&window, 20), wanted, "{leaves}");
        one_step(&mut window, &before);
    }
}

/// Trop de sous-réseaux, ou un trop long : refusé par Entrée, le texte reste et dit pourquoi ; en partant, un message le cite.
#[test]
fn un_texte_refuse_reste_sous_les_yeux() {
    let many = (0..17).map(|own| format!("10.{own}.0.0/16"));
    let many = many.collect::<Vec<_>>().join(", ");
    let long = format!("{}/24", "1".repeat(90));
    for (text, why) in [
        (many, "16 sous-réseaux au plus."),
        (long, "80 caractères au plus"),
    ] {
        for size in [[470.0, 540.0], [1280.0, 800.0]] {
            let mut window = typing(size, &[(20, &["10.0.20.0/24"])]);
            let before = document(&window);
            window.key_press_modifiers(Modifiers::COMMAND, Key::A);
            window.step();
            window.event(Event::Paste(text.clone()));
            window.run();
            key(&mut window, Key::Enter);
            settle(&mut window);
            assert_eq!(document(&window), before, "{size:?}");
            assert_eq!(value(&window, &field(20)), text, "{size:?}");
            assert_eq!(focused(&window), Some(field(20)), "{size:?}");
            let told = said(&window, &field(20));
            assert!(told.contains(why), "{size:?} {told}");
            let note = find(&window, Role::Label, &told).unwrap().rect();
            assert!(place(&window).contains_rect(note), "{size:?} {note:?}");
            // On corrige : le reproche s'en va.
            key(&mut window, Key::Backspace);
            assert!(!said(&window, &field(20)).contains(why), "{size:?}");
            key(&mut window, Key::Tab);
            settle(&mut window);
            assert_eq!(document(&window), before, "{size:?}");
            assert!(message(&window).contains("n'a pas été gardé."), "{size:?}");
            assert_eq!(value(&window, &field(20)), "10.0.20.0/24", "{size:?}");
        }
    }
}

/// Rien ne se corrige : ce qui étonne se garde tel quel, et se dit sous le champ.
#[test]
fn ce_qui_etonne_se_garde_et_s_annonce() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        for (text, told) in [
            ("10.0.20.5/24", "10.0.20.5/24 compte pour 10.0.20.0/24."),
            (
                "10.0.20.0",
                "« 10.0.20.0 » n'a pas de masque : il ne compte pas dans l'adressage.",
            ),
            (
                "10.0.20.0/33",
                "« 10.0.20.0/33 » : ce masque n'existe pas. Il ne compte pas dans l'adressage.",
            ),
            (
                "DHCP",
                "« DHCP » n'est pas un sous-réseau : il ne compte pas dans l'adressage.",
            ),
            ("10.0.0.0/16", "10.0.0.0/16 chevauche 10.0.30.0/24, du VLAN 30."),
        ] {
            let mut window = typing(size, &[(30, &["10.0.30.0/24"])]);
            letters(&mut window, text);
            key(&mut window, Key::Enter);
            settle(&mut window);
            assert_eq!(subnets(&window, 20), [text], "{size:?}");
            assert_eq!(value(&window, &field(20)), text, "{size:?}");
            assert_eq!(said(&window, &field(20)), told, "{size:?}");
            let note = find(&window, Role::Label, told).unwrap().rect();
            assert!(place(&window).contains_rect(note), "{size:?} {text} {note:?}");
        }
    }
}

/// Ce qu'un fichier apporte et qui ne se lit pas reste, même quand on en ajoute un autre ; en lecture seule aussi, cela s'annonce.
#[test]
fn une_valeur_importee_illisible_reste_et_s_annonce() {
    let imported: &[(u16, &[&str])] = &[(20, &["étage 2", "10.0.20.0/24"])];
    let told = "« étage 2 » n'est pas un sous-réseau : il ne compte pas dans l'adressage.";
    let mut window = typing([1280.0, 800.0], imported);
    assert_eq!(said(&window, &field(20)), told);
    key(&mut window, Key::End);
    letters(&mut window, ", 10.0.21.0/24");
    key(&mut window, Key::Enter);
    assert_eq!(subnets(&window, 20), ["étage 2", "10.0.20.0/24", "10.0.21.0/24"]);
    for size in SIZES {
        let mut window = with_subnets(size, imported);
        window.state_mut().session_mut().freeze(true);
        settle(&mut window);
        open(&mut window);
        unfold(&mut window, 20);
        let before = document(&window);
        press(&mut window, Role::TextInput, &field(20));
        letters(&mut window, "x");
        assert_eq!(value(&window, &field(20)), "étage 2, 10.0.20.0/24", "{size:?}");
        assert_eq!(said(&window, &field(20)), told, "{size:?}");
        for pressed in [Key::Enter, Key::Delete, Key::Tab] {
            key(&mut window, pressed);
        }
        assert_eq!(document(&window), before, "{size:?}");
    }
}

/// Le VLAN part pendant que l'on tape, ou le schéma passe en lecture seule : ce qui était tapé se dit perdu, et se copie.
#[test]
fn ce_qui_se_tapait_ne_part_pas_en_silence() {
    let mut window = typing([1280.0, 800.0], &[]);
    letters(&mut window, "10.0.20.0/24");
    let number = VlanId::new(20).unwrap();
    let command = kyf_app::Command::RemoveVlan { number };
    window.state_mut().session_mut().play(&command).unwrap();
    window.run();
    let told = message(&window);
    assert!(told.contains("« 10.0.20.0/24 » n'a pas été gardé."), "{told}");
    for name in [name_field(20), field(20)] {
        let mut window = typing([1280.0, 800.0], &[]);
        press(&mut window, Role::TextInput, &name);
        retype(&mut window, "10.0.20.0/24");
        window.state_mut().session_mut().freeze(true);
        key(&mut window, Key::Tab);
        settle(&mut window);
        assert!(subnets(&window, 20).is_empty(), "{name}");
        let told = message(&window);
        let wanted = "« 10.0.20.0/24 » n'a pas été gardé : lecture seule.";
        assert!(told.contains(wanted), "{name} {told}");
        assert!(is_shown(&window, PANEL), "{name}");
    }
}

#[cfg(windows)]
mod images {
    use super::*;
    use std::path::PathBuf;
    use std::sync::PoisonError;

    /// Ce que les VLAN ont déjà, et ce que l'on tape dans le 20, puis Entrée.
    type Scene = (
        &'static str,
        &'static [(u16, &'static [&'static str])],
        &'static str,
    );

    #[test]
    #[ignore = "ne contrôle rien : à lancer avec --ignored pour regarder les images"]
    fn ecrire_les_sous_reseaux() {
        let folder = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from).unwrap();
        let _turn = crate::images::TURN.lock().unwrap_or_else(PoisonError::into_inner);
        std::fs::create_dir_all(&folder).unwrap();
        let many = "10.0.20.0/24, 10.1.0.0/24, 10.2.0.0/24, 10.3.0.0/24, 10.4.0.0/24, 10.5.0.0/24, 10.6.0.0/24, \
                    10.7.0.0/24, 10.8.0.0/24, 10.9.0.0/24, 10.10.0.0/24, 10.11.0.0/24, 10.12.0.0/24, 10.13.0.0/24, \
                    10.14.0.0/24, 10.15.0.0/24, 10.16.0.0/24";
        let scenes: [Scene; 6] = [
            ("01-vide", &[], ""),
            ("02-ecrit", &[], "10.0.20.0/24, 2001:db8:20::/64"),
            ("03-etonne", &[], "10.0.20.5/24, DHCP"),
            ("04-chevauche", &[(30, &["10.0.30.0/24"])], "10.0.0.0/16"),
            ("05-refuse", &[], many),
            ("06-lecture-seule", &[(20, &["10.0.20.0/24", "étage 2"])], ""),
        ];
        let only = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
        for (theme, tone) in [
            (Theme::Light, "clair"),
            (Theme::Dark, "fonce"),
            (Theme::Dark, "contraste"),
        ] {
            for size in SIZES {
                for (name, all, text) in scenes {
                    let file = format!("{name}-{tone}-{}x{}.png", size[0], size[1]);
                    if !only.split(',').all(|part| file.contains(part)) {
                        continue;
                    }
                    let app = App::with(Sample::Siege, "Carte d'essai".to_owned());
                    let mut window = fresh(builder(theme, size, 1.0).wgpu(), app);
                    window.state_mut().draw_window(true);
                    if tone == "contraste" {
                        theme::set_contrast(&window.ctx, true);
                    }
                    settle(&mut window);
                    with_known(&mut window);
                    let next = noting(&document(&window), all);
                    put(&mut window, next);
                    let locks = name.contains("lecture");
                    window.state_mut().session_mut().freeze(locks);
                    open(&mut window);
                    unfold(&mut window, 20);
                    press(&mut window, Role::TextInput, &field(20));
                    if !text.is_empty() {
                        window.event(Event::Paste(text.to_owned()));
                        window.run();
                        key(&mut window, Key::Enter);
                    }
                    settle(&mut window);
                    window.render().unwrap().save(folder.join(file)).unwrap();
                }
            }
        }
    }
}
