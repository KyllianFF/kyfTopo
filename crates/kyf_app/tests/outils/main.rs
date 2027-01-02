//! Les outils, sans fenêtre : on leur donne des événements, et l'on regarde le document, le choix et l'historique.
#![cfg(test)]

mod add;
mod areas;
mod attach;
mod connect;
mod gestures;
mod keyboard;
mod listing;
mod notes;
mod random;
mod relate;
mod tight;
mod together;

use kyf_app::clipboard::Clipboard;
use kyf_app::session::Session;
use kyf_app::shortcuts::{Action, Arrow, Chord, Key, Mods};
use kyf_app::tools::{Button, Buttons, Effect, Input, Tools};
use kyf_model::{Device, Document, Link, Medium, ObjectId, Position};
use kyf_scene::{Point, View};

fn id(text: &str) -> ObjectId {
    ObjectId::new(text)
}

fn ids(texts: &str) -> Vec<ObjectId> {
    texts.split_whitespace().map(id).collect()
}

fn device(name: &str, x: f64, y: f64) -> Device {
    Device::new(id(name), "switch", name.to_uppercase(), Position { x, y })
}

fn link(name: &str, a: &str, b: &str) -> Link {
    Link::new(id(name), id(a), id(b), Medium::Copper)
}

fn document(devices: Vec<Device>, links: Vec<Link>) -> Document {
    Document::new("Essai", devices, links).unwrap()
}

/// Trois équipements loin les uns des autres : aucun n'attire les deux autres. `ab` relie les deux premiers.
fn trio() -> Document {
    let devices = vec![
        device("a", 0.0, 0.0),
        device("b", 400.0, 130.0),
        device("c", 210.0, 470.0),
    ];
    document(devices, vec![link("ab", "a", "b"), link("bc", "b", "c")])
}

/// Un schéma ouvert, les outils, et de quoi les conduire. Les points sont ceux du plan : la vue fait le reste.
struct Bench {
    session: Session,
    clipboard: Clipboard,
    tools: Tools,
    mods: Mods,
    buttons: Buttons,
}

impl Bench {
    /// Le coin du plan est au milieu d'un écran de 1 200 sur 1 000.
    fn new(document: Document, zoom: f64) -> Self {
        let mut session = Session::new(document);
        session.resize(1200.0, 1000.0);
        session.set_view(View {
            zoom,
            origin: Point::new(-600.0 / zoom, -500.0 / zoom),
        });
        Self {
            session,
            clipboard: Clipboard::default(),
            tools: Tools::default(),
            mods: Mods::NONE,
            buttons: Buttons::default(),
        }
    }

    fn give(&mut self, input: Input) -> Effect {
        self.tools.handle(input, &mut self.session, &mut self.clipboard)
    }

    fn screen(&self, x: f64, y: f64) -> Point {
        self.session.view().to_screen(Point::new(x, y))
    }

    fn press_at(&mut self, at: Point, button: Button) -> Effect {
        match button {
            Button::Primary => self.buttons.primary = true,
            Button::Secondary => self.buttons.secondary = true,
            Button::Middle => self.buttons.middle = true,
        }
        let mods = self.mods;
        self.give(Input::Press { at, button, mods })
    }

    fn release_at(&mut self, at: Point, button: Button) -> Effect {
        match button {
            Button::Primary => self.buttons.primary = false,
            Button::Secondary => self.buttons.secondary = false,
            Button::Middle => self.buttons.middle = false,
        }
        let mods = self.mods;
        self.give(Input::Release { at, button, mods })
    }

    fn move_at(&mut self, at: Point) {
        assert_eq!(self.give(Input::Move { at }), Effect::None);
        self.tick(0.0);
    }

    fn tick(&mut self, seconds: f64) {
        let (mods, buttons) = (self.mods, self.buttons);
        let tick = Input::Tick {
            seconds,
            mods,
            buttons,
        };
        assert_eq!(self.give(tick), Effect::None);
    }

    fn press(&mut self, x: f64, y: f64) {
        let at = self.screen(x, y);
        assert_eq!(self.press_at(at, Button::Primary), Effect::None);
    }

    fn move_to(&mut self, x: f64, y: f64) {
        let at = self.screen(x, y);
        self.move_at(at);
    }

    fn release(&mut self, x: f64, y: f64) {
        let at = self.screen(x, y);
        assert_eq!(self.release_at(at, Button::Primary), Effect::None);
    }

    fn click(&mut self, x: f64, y: f64) {
        self.press(x, y);
        self.release(x, y);
    }

    fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.press(from.0, from.1);
        self.move_to(f64::midpoint(from.0, to.0), f64::midpoint(from.1, to.1));
        self.move_to(to.0, to.1);
        self.release(to.0, to.1);
    }

    fn key(&mut self, mods: Mods, key: Key) -> Effect {
        let chord = Chord::new(mods, key);
        self.give(Input::KeyDown { chord, repeat: false })
    }

    fn repeat(&mut self, mods: Mods, key: Key) -> Effect {
        let chord = Chord::new(mods, key);
        self.give(Input::KeyDown { chord, repeat: true })
    }

    /// Appuie puis relâche.
    fn tap(&mut self, mods: Mods, key: Key) -> Effect {
        let effect = self.key(mods, key);
        assert_eq!(self.give(Input::KeyUp(key)), Effect::None);
        effect
    }

    fn arrow(&mut self, mods: Mods, arrow: Arrow) {
        assert_eq!(self.tap(mods, Key::Arrow(arrow)), Effect::None);
    }

    fn act(&mut self, action: Action) -> Effect {
        self.tools.act(action, &mut self.session, &mut self.clipboard)
    }

    fn select(&mut self, names: &str) {
        self.session.select_only(ids(names));
    }

    fn chosen(&self) -> Vec<&str> {
        self.session.selection().iter().map(ObjectId::as_str).collect()
    }

    /// Les places de tous les équipements, dans l'ordre du document.
    fn places(&self) -> Vec<(f64, f64)> {
        let devices = self.session.document().devices().iter();
        devices
            .map(|device| (device.position.x, device.position.y))
            .collect()
    }

    /// Le nombre de pas à annuler. Tout est refait ensuite.
    fn steps(&mut self) -> usize {
        let mut steps = 0;
        while self.session.undo().unwrap() {
            steps += 1;
        }
        for _ in 0..steps {
            assert!(self.session.redo().unwrap());
        }
        steps
    }

    /// Calcule le plan qui manque, comme le fera la fenêtre.
    fn settle(&mut self) {
        if let Some(draft) = self.session.draft() {
            assert!(self.session.receive(draft.compute()));
        }
    }
}
