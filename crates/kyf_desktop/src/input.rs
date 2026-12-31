//! Les événements d'egui, traduits pour les outils. Aucune règle ici : elles sont dans [`kyf_app::tools`].

use eframe::egui::{self, PointerButton};
use kyf_app::shortcuts::{Arrow, Chord, Key, Mods};
use kyf_app::tools::{Button, Buttons};

/// Les touches tenues.
pub fn mods(modifiers: egui::Modifiers) -> Mods {
    Mods {
        ctrl: modifiers.command,
        shift: modifiers.shift,
        alt: modifiers.alt,
    }
}

/// Un bouton de la souris que les outils connaissent.
pub fn button(button: PointerButton) -> Option<Button> {
    match button {
        PointerButton::Primary => Some(Button::Primary),
        PointerButton::Secondary => Some(Button::Secondary),
        PointerButton::Middle => Some(Button::Middle),
        PointerButton::Extra1 | PointerButton::Extra2 => None,
    }
}

/// Les boutons tenus.
pub fn buttons(pointer: &egui::PointerState) -> Buttons {
    Buttons {
        primary: pointer.button_down(PointerButton::Primary),
        secondary: pointer.button_down(PointerButton::Secondary),
        middle: pointer.button_down(PointerButton::Middle),
    }
}

/// Une touche. `physical` : sa place sur le clavier. `None` pour celles qui ne servent pas, et pour un signe tapé sans Ctrl : il
/// arrive par son texte.
pub fn key(key: egui::Key, physical: Option<egui::Key>, modifiers: egui::Modifiers) -> Option<Key> {
    let named = match key {
        egui::Key::ArrowLeft => Key::Arrow(Arrow::Left),
        egui::Key::ArrowRight => Key::Arrow(Arrow::Right),
        egui::Key::ArrowUp => Key::Arrow(Arrow::Up),
        egui::Key::ArrowDown => Key::Arrow(Arrow::Down),
        egui::Key::Delete => Key::Delete,
        egui::Key::Backspace => Key::Backspace,
        egui::Key::Enter => Key::Enter,
        egui::Key::Space => Key::Space,
        egui::Key::Escape => Key::Escape,
        egui::Key::Menu => Key::Menu,
        egui::Key::F2 => Key::F2,
        egui::Key::F10 => Key::F10,
        egui::Key::F12 => Key::F12,
        _ if !modifiers.command => return None,
        egui::Key::Tab => Key::Tab,
        egui::Key::PageUp => Key::PageUp,
        egui::Key::PageDown => Key::PageDown,
        egui::Key::Plus => Key::Char('+'),
        egui::Key::Minus => Key::Char('-'),
        egui::Key::Equals => Key::Char('='),
        // Sur un clavier AZERTY, Ctrl et la touche « 0 » ne donnent pas un 0 : la place de la touche compte aussi.
        _ => match (sign(key), physical.and_then(sign)) {
            (_, Some(digit)) if digit.is_ascii_digit() => Key::Char(digit),
            (Some(sign), _) => Key::Char(sign),
            _ => return None,
        },
    };
    Some(named)
}

/// Le signe d'une lettre ou d'un chiffre.
fn sign(key: egui::Key) -> Option<char> {
    let mut name = key.name().chars();
    let sign = name.next().filter(char::is_ascii_alphanumeric)?;
    name.next().is_none().then_some(sign)
}

/// Un texte tapé : un raccourci par signe. L'espace n'en est pas : sa touche arrive à part.
pub fn typed(text: &str) -> impl Iterator<Item = Chord> {
    let signs = text.chars().filter(|sign| !sign.is_whitespace());
    signs.map(|sign| Chord::key(Key::Char(sign)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;
    use kyf_app::shortcuts::{Action, find};

    #[test]
    fn chaque_touche_mene_a_son_action() {
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        for (typed, physical, held, action) in [
            (egui::Key::Z, None, Modifiers::COMMAND, Action::Undo),
            // La touche Z d'un clavier AZERTY est à la place du W.
            (egui::Key::Z, Some(egui::Key::W), Modifiers::COMMAND, Action::Undo),
            (egui::Key::Z, None, ctrl_shift, Action::Redo),
            (egui::Key::Y, None, Modifiers::COMMAND, Action::Redo),
            (
                egui::Key::A,
                Some(egui::Key::Q),
                Modifiers::COMMAND,
                Action::SelectAll,
            ),
            (
                egui::Key::Num0,
                Some(egui::Key::Num0),
                Modifiers::COMMAND,
                Action::ZoomReset,
            ),
            (
                egui::Key::Num1,
                Some(egui::Key::Num1),
                Modifiers::COMMAND,
                Action::Fit,
            ),
            (egui::Key::Equals, None, Modifiers::COMMAND, Action::ZoomIn),
            (egui::Key::Delete, None, Modifiers::NONE, Action::Delete),
            (egui::Key::F10, None, Modifiers::SHIFT, Action::OpenMenu),
            (egui::Key::Menu, None, Modifiers::NONE, Action::OpenMenu),
            (egui::Key::F2, None, Modifiers::NONE, Action::Rename),
            (egui::Key::D, None, Modifiers::COMMAND, Action::Duplicate),
        ] {
            let chord = Chord::new(mods(held), key(typed, physical, held).unwrap());
            assert_eq!(find(chord).map(|line| line.action), Some(action), "{typed:?}");
        }
        // Sans Ctrl, une lettre n'est qu'un texte.
        assert_eq!(key(egui::Key::V, None, Modifiers::NONE), None);
        let actions = super::typed("h V+/A").filter_map(find).map(|line| line.action);
        let expected = [
            Action::PickHand,
            Action::PickSelect,
            Action::ZoomIn,
            Action::Insert,
            Action::Add,
        ];
        assert_eq!(actions.collect::<Vec<_>>(), expected);
    }
}
