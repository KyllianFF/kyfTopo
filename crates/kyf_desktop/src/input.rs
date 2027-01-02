//! Les événements d'egui, traduits pour les outils. Aucune règle ici : elles sont dans [`kyf_app::tools`].

use eframe::egui::{self, Event, Modifiers, PointerButton};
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
        egui::Key::F6 => Key::F6,
        egui::Key::F10 => Key::F10,
        egui::Key::F12 => Key::F12,
        _ if !modifiers.command => return None,
        egui::Key::Tab => Key::Tab,
        egui::Key::PageUp => Key::PageUp,
        egui::Key::PageDown => Key::PageDown,
        egui::Key::Plus => Key::Char('+'),
        egui::Key::Minus => Key::Char('-'),
        egui::Key::Equals => Key::Char('='),
        egui::Key::Comma => Key::Char(','),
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

/// Espace presse le bouton qui a le clavier : la lettre qui vient avec elle n'est pour aucun champ, même celui que ce bouton ouvre. À
/// appeler avant tout le reste.
pub fn spend_space(ctx: &egui::Context) {
    if ctx.memory(|memory| memory.focused()).is_none() || ctx.text_edit_focused() {
        return;
    }
    ctx.input_mut(|input| {
        let all = &mut input.events;
        let pressed = all.iter().position(|event| is_press(event, egui::Key::Space));
        let letter = pressed.map(|rank| rank + 1);
        if let Some(rank) =
            letter.filter(|rank| matches!(all.get(*rank), Some(Event::Text(text)) if text == " "))
        {
            all.remove(rank);
        }
    });
}

/// Tenue avec Alt ou Ctrl, Entrée ou Espace n'est pas un clic : egui en ferait un sur le bouton qui a le clavier, « Annuler » ou « Désactiver ».
/// Un champ garde les siennes. Vrai si c'est Alt+Entrée, sauf là où `answers` y répond déjà. À appeler avant tout le reste.
pub fn spend_chords(ctx: &egui::Context, answers: impl Fn(egui::Id) -> bool) -> bool {
    let focused = ctx.memory(|memory| memory.focused());
    let Some(focused) = focused.filter(|_| !ctx.text_edit_focused()) else {
        return false;
    };
    let answers = answers(focused);
    let mut asks = false;
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let Event::Key {
                key: key @ (egui::Key::Enter | egui::Key::Space),
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let is_own = *key == egui::Key::Enter && modifiers.alt && !modifiers.command;
            if !modifiers.alt && !modifiers.command || is_own && answers {
                return true;
            }
            asks |= is_own && !repeat;
            false
        });
    });
    asks
}

/// Une ligne de menu vient d'être choisie : si c'est par Entrée, cette touche ne ferme pas le champ qui s'ouvre. Ce qui est tapé ensuite
/// est pour lui.
pub fn spend_enter(ctx: &egui::Context) {
    ctx.input_mut(|input| {
        if input.pointer.any_released() {
            return;
        }
        // Après Espace, Entrée est déjà pour le champ.
        let presses = |event: &Event| is_press(event, egui::Key::Enter) || is_press(event, egui::Key::Space);
        let first = input.events.iter().position(presses);
        if let Some(rank) = first.filter(|rank| is_press(&input.events[*rank], egui::Key::Enter)) {
            input.events.remove(rank);
        }
    });
}

fn is_press(event: &Event, wanted: egui::Key) -> bool {
    matches!(event, Event::Key { key, pressed: true, .. } if *key == wanted)
}

/// Un texte tapé : un raccourci par signe. L'espace n'en est pas : sa touche arrive à part.
pub fn typed(text: &str) -> impl Iterator<Item = Chord> {
    let signs = text.chars().filter(|sign| !sign.is_whitespace());
    signs.map(|sign| Chord::key(Key::Char(sign)))
}

/// Ctrl relâché juste avant V demande encore un collage pendant ce temps, en secondes.
const JUST_LEFT: f64 = 0.5;

/// Où en est Ctrl, pour [`Pasting`].
#[derive(Clone, Copy, Debug, Default)]
enum Ctrl {
    /// Rien ne dit qu'un Ctrl+V soit pour le plan.
    #[default]
    Away,
    /// Enfoncé seul, ici, le clavier étant au plan.
    Held,
    /// Relâché à cet instant, et aucune touche depuis.
    Left(f64),
}

/// Retrouve les Ctrl+V que rien n'annonce. Quand Windows n'a ni texte ni image à donner, un fichier copié par exemple, egui avale
/// l'appui : V se relâche sans s'être enfoncée. Mais Win+V, ou V tenue depuis une autre fenêtre, font de même : au moindre doute,
/// rien ne se colle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pasting {
    held: Modifiers,
    ctrl: Ctrl,
    /// La touche Windows est tenue.
    has_win: bool,
    /// L'appui en cours sur V est arrivé, en lettre ou en collage.
    has_v: bool,
    /// Le clavier était au plan à la dernière image.
    was_plan: bool,
}

impl Pasting {
    /// Les événements d'une image, un collage à la place de chaque V relâchée qui en cache un. `is_plan` : le clavier est au plan.
    /// À appeler à chaque image.
    pub fn complete(&mut self, events: Vec<Event>, now: f64, is_plan: bool) -> Vec<Event> {
        // Un champ qui vient de se fermer a pu recevoir l'appui.
        let is_plan = std::mem::replace(&mut self.was_plan, is_plan) && is_plan;
        if !is_plan {
            self.ctrl = Ctrl::Away;
        }
        let events = events.into_iter().map(|event| {
            let hides_paste = self.see(&event, now);
            if hides_paste && is_plan {
                Event::Paste(String::new())
            } else {
                event
            }
        });
        let events = events.collect();
        if !is_plan {
            self.ctrl = Ctrl::Away;
        }
        events
    }

    /// Vrai si cet événement est le seul signe d'un Ctrl+V.
    fn see(&mut self, event: &Event, now: f64) -> bool {
        match event {
            Event::WindowFocused(_) => {
                *self = Self {
                    was_plan: self.was_plan,
                    ..Self::default()
                };
            }
            Event::ModifiersChanged(held) => {
                let before = std::mem::replace(&mut self.held, *held);
                self.ctrl = match self.ctrl {
                    _ if held.command_only() && !before.command && !self.has_win => Ctrl::Held,
                    Ctrl::Held if held.is_none() => Ctrl::Left(now),
                    _ => Ctrl::Away,
                };
            }
            // Maj+Inser colle aussi, sans V.
            Event::Paste(_) | Event::PasteImage(_) => self.has_v = self.held.command,
            Event::Key {
                key: egui::Key::V,
                pressed: false,
                ..
            } => {
                let is_asked = match self.ctrl {
                    Ctrl::Away => false,
                    Ctrl::Held => true,
                    Ctrl::Left(at) => now - at < JUST_LEFT,
                };
                if matches!(self.ctrl, Ctrl::Left(_)) {
                    self.ctrl = Ctrl::Away;
                }
                return !std::mem::take(&mut self.has_v) && is_asked;
            }
            Event::Key { key, pressed, .. } => {
                let is_win = matches!(key, egui::Key::SuperLeft | egui::Key::SuperRight);
                if is_win {
                    self.has_win = *pressed;
                }
                if *pressed {
                    self.has_v |= *key == egui::Key::V;
                    if is_win || matches!(self.ctrl, Ctrl::Left(_)) {
                        self.ctrl = Ctrl::Away;
                    }
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
