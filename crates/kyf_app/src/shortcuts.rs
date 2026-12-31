//! Les raccourcis : une seule table, pour les touches et pour ce qu'en disent les boutons.

/// Une flèche du clavier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrow {
    /// Vers la gauche.
    Left,
    /// Vers la droite.
    Right,
    /// Vers le haut.
    Up,
    /// Vers le bas.
    Down,
}

impl Arrow {
    /// Les quatre.
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Up, Self::Down];

    /// Sa direction, de longueur 1. Vers le bas, `y` grandit.
    pub fn way(self) -> (f64, f64) {
        match self {
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::Up => (0.0, -1.0),
            Self::Down => (0.0, 1.0),
        }
    }
}

/// Une touche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Un signe. Sans Ctrl, c'est le caractère tapé, tel que le texte l'apporte ; avec, celui de la touche.
    Char(char),
    /// Une flèche.
    Arrow(Arrow),
    /// Suppr.
    Delete,
    /// Retour arrière.
    Backspace,
    /// Entrée.
    Enter,
    /// Espace.
    Space,
    /// Échap.
    Escape,
    /// F2.
    F2,
    /// La touche Menu.
    Menu,
    /// F10.
    F10,
    /// F12.
    F12,
}

/// Les touches tenues avec une autre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods {
    /// Ctrl.
    pub ctrl: bool,
    /// Maj.
    pub shift: bool,
    /// Alt.
    pub alt: bool,
}

impl Mods {
    /// Aucune.
    pub const NONE: Self = Self {
        ctrl: false,
        shift: false,
        alt: false,
    };
    /// Ctrl seule.
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    /// Maj seule.
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    /// Alt seule.
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };

    /// Vrai si l'on ajoute au choix au lieu de le remplacer.
    pub fn adds(self) -> bool {
        self.ctrl || self.shift
    }
}

/// Une touche, et ce qui est tenu avec.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    /// La touche.
    pub key: Key,
    /// Ce qui est tenu avec.
    pub mods: Mods,
}

impl Chord {
    /// Une touche et ce qui est tenu avec.
    pub const fn new(mods: Mods, key: Key) -> Self {
        Self { key, mods }
    }

    /// Une touche seule.
    pub const fn key(key: Key) -> Self {
        Self::new(Mods::NONE, key)
    }

    /// Vrai si ce qui vient d'être tapé vaut ce raccourci.
    fn matches(self, typed: Self) -> bool {
        // Échap arrête un geste, et des touches peuvent être tenues pour lui.
        if self.key == Key::Escape {
            return typed.key == Key::Escape;
        }
        let (Key::Char(own), Key::Char(other)) = (self.key, typed.key) else {
            return self == typed;
        };
        if own.to_lowercase().ne(other.to_lowercase()) || self.mods.ctrl != typed.mods.ctrl {
            return false;
        }
        // Un signe tapé vaut par lui-même : Maj ou AltGr ont pu servir à l'écrire. Avec Ctrl, Alt en ferait AltGr, et Maj ne compte
        // que sur une lettre : le 0 d'un clavier AZERTY en a besoin.
        let is_same_shift = !own.is_alphabetic() || self.mods.shift == typed.mods.shift;
        !self.mods.ctrl || !typed.mods.alt && is_same_shift
    }

    /// Son nom sur une bulle : « Ctrl+Z », « Suppr ».
    pub fn text(self) -> String {
        let mut text = String::new();
        for (held, name) in [
            (self.mods.ctrl, "Ctrl+"),
            (self.mods.alt, "Alt+"),
            (self.mods.shift, "Maj+"),
        ] {
            if held {
                text += name;
            }
        }
        match self.key {
            Key::Char(sign) => text.extend(sign.to_uppercase()),
            Key::Arrow(Arrow::Left) => text += "←",
            Key::Arrow(Arrow::Right) => text += "→",
            Key::Arrow(Arrow::Up) => text += "↑",
            Key::Arrow(Arrow::Down) => text += "↓",
            Key::Delete => text += "Suppr",
            Key::Backspace => text += "Retour arrière",
            Key::Enter => text += "Entrée",
            Key::Space => text += "Espace",
            Key::Escape => text += "Échap",
            Key::F2 => text += "F2",
            Key::Menu => text += "Menu",
            Key::F10 => text += "F10",
            Key::F12 => text += "F12",
        }
        text
    }
}

/// Ce qu'une touche ou un bouton demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Annuler le dernier pas.
    Undo,
    /// Rétablir le premier pas annulé.
    Redo,
    /// Choisir tous les équipements.
    SelectAll,
    /// Retirer ce qui est choisi.
    Delete,
    /// Prendre l'outil Sélection.
    PickSelect,
    /// Prendre la main.
    PickHand,
    /// Ouvrir ou fermer le catalogue. À la fenêtre.
    Add,
    /// Chercher un équipement à poser sous le pointeur.
    Insert,
    /// Poser un switch sous le pointeur, si rien n'est choisi.
    AddSwitch,
    /// Poser un pare-feu, de même.
    AddFirewall,
    /// Prendre un câble en main ; si un équipement est choisi, il en part.
    Connect,
    /// Copier les équipements choisis et leurs câbles.
    Copy,
    /// Coller la copie.
    Paste,
    /// Copier et coller d'un coup, juste à côté.
    Duplicate,
    /// Changer le nom de l'équipement choisi, s'il est seul.
    Rename,
    /// Déplacer ce qui est choisi, ou le plan si rien ne l'est.
    Step(Arrow),
    /// Choisir l'objet qui a le clavier.
    Choose,
    /// Ouvrir le menu de ce qui est choisi.
    OpenMenu,
    /// S'approcher.
    ZoomIn,
    /// S'éloigner.
    ZoomOut,
    /// Revenir à 100 %.
    ZoomReset,
    /// Montrer tout le plan. À la fenêtre : elle connaît la place des barres.
    Fit,
    /// Montrer ou cacher les mesures. À la fenêtre.
    Measures,
    /// Renoncer. Une fois le geste en cours abandonné, le reste est à la fenêtre : menu, texte cherché, puis choix.
    Cancel,
}

/// Une ligne de la table.
#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    /// Ce qu'elle fait.
    pub action: Action,
    /// Ses touches. La première est celle que l'on montre.
    pub chords: &'static [Chord],
    /// Le nom court, pour un bouton, un menu ou le lecteur d'écran.
    pub name: &'static str,
    /// La bulle entière, touche comprise.
    pub tip: &'static str,
    /// Vrai si la touche tenue recommence.
    pub repeats: bool,
}

impl Shortcut {
    /// La touche à montrer à droite d'un menu.
    pub fn key(&self) -> String {
        self.chords.first().map_or_else(String::new, |chord| chord.text())
    }
}

const fn ctrl(sign: char) -> Chord {
    Chord::new(Mods::CTRL, Key::Char(sign))
}

const fn sign(sign: char) -> Chord {
    Chord::key(Key::Char(sign))
}

const fn arrow(arrow: Arrow) -> [Chord; 2] {
    let key = Key::Arrow(arrow);
    [Chord::key(key), Chord::new(Mods::SHIFT, key)]
}

const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ..Mods::CTRL
};
const LEFT: [Chord; 2] = arrow(Arrow::Left);
const RIGHT: [Chord; 2] = arrow(Arrow::Right);
const UP: [Chord; 2] = arrow(Arrow::Up);
const DOWN: [Chord; 2] = arrow(Arrow::Down);

const fn step(arrow: Arrow, chords: &'static [Chord], name: &'static str, tip: &'static str) -> Shortcut {
    Shortcut {
        action: Action::Step(arrow),
        chords,
        name,
        tip,
        repeats: true,
    }
}

/// Tous les raccourcis du plan. Aucun n'agit dans un champ, sauf Échap et F12.
pub const ALL: &[Shortcut] = &[
    Shortcut {
        action: Action::Undo,
        chords: &[ctrl('z')],
        name: "Annuler",
        tip: "Annuler (Ctrl+Z)",
        repeats: true,
    },
    Shortcut {
        action: Action::Redo,
        chords: &[ctrl('y'), Chord::new(CTRL_SHIFT, Key::Char('z'))],
        name: "Rétablir",
        tip: "Rétablir (Ctrl+Y)",
        repeats: true,
    },
    Shortcut {
        action: Action::PickSelect,
        chords: &[sign('v')],
        name: "Sélection",
        tip: "Sélection : choisir, déplacer, régler (V)",
        repeats: false,
    },
    Shortcut {
        action: Action::PickHand,
        chords: &[sign('h')],
        name: "Déplacer le plan",
        tip: "Déplacer le plan : glisser fait défiler (H, ou maintenir Espace)",
        repeats: false,
    },
    Shortcut {
        action: Action::SelectAll,
        chords: &[ctrl('a')],
        name: "Tout choisir",
        tip: "Choisir tous les équipements (Ctrl+A)",
        repeats: false,
    },
    Shortcut {
        action: Action::Delete,
        chords: &[Chord::key(Key::Delete), Chord::key(Key::Backspace)],
        name: "Supprimer",
        tip: "Supprimer (Suppr) ; Ctrl+Z annule",
        repeats: false,
    },
    Shortcut {
        action: Action::Add,
        chords: &[sign('a')],
        name: "Ajouter",
        tip: "Ajouter un équipement (A) ; « / » sur le plan insère sous le pointeur",
        repeats: false,
    },
    Shortcut {
        action: Action::Insert,
        chords: &[sign('/')],
        name: "Insérer sous le pointeur",
        tip: "Insérer un équipement sous le pointeur (/)",
        repeats: false,
    },
    Shortcut {
        action: Action::AddSwitch,
        chords: &[sign('s')],
        name: "Poser un switch",
        tip: "Poser un switch sous le pointeur (S), quand rien n'est choisi",
        repeats: false,
    },
    Shortcut {
        action: Action::AddFirewall,
        chords: &[sign('f')],
        name: "Poser un pare-feu",
        tip: "Poser un pare-feu sous le pointeur (F), quand rien n'est choisi",
        repeats: false,
    },
    Shortcut {
        action: Action::Connect,
        chords: &[sign('c')],
        name: "Connecter",
        tip: "Connecter : prendre un câble en main, puis cliquer les deux équipements et choisir leurs ports (C, quand rien n'est choisi)",
        repeats: false,
    },
    Shortcut {
        action: Action::Copy,
        chords: &[ctrl('c')],
        name: "Copier",
        tip: "Copier (Ctrl+C)",
        repeats: false,
    },
    Shortcut {
        action: Action::Paste,
        chords: &[ctrl('v')],
        name: "Coller",
        tip: "Coller (Ctrl+V)",
        repeats: false,
    },
    Shortcut {
        action: Action::Duplicate,
        chords: &[ctrl('d')],
        name: "Dupliquer",
        tip: "Dupliquer (Ctrl+D)",
        repeats: false,
    },
    Shortcut {
        action: Action::Rename,
        chords: &[Chord::key(Key::F2)],
        name: "Renommer",
        tip: "Renommer (F2)",
        repeats: false,
    },
    step(
        Arrow::Left,
        &LEFT,
        "Déplacer à gauche",
        "Déplacer à gauche (←) ; au plus juste avec Maj",
    ),
    step(
        Arrow::Right,
        &RIGHT,
        "Déplacer à droite",
        "Déplacer à droite (→) ; au plus juste avec Maj",
    ),
    step(
        Arrow::Up,
        &UP,
        "Déplacer en haut",
        "Déplacer en haut (↑) ; au plus juste avec Maj",
    ),
    step(
        Arrow::Down,
        &DOWN,
        "Déplacer en bas",
        "Déplacer en bas (↓) ; au plus juste avec Maj",
    ),
    Shortcut {
        action: Action::Choose,
        chords: &[
            Chord::key(Key::Enter),
            Chord::new(Mods::CTRL, Key::Enter),
            Chord::new(Mods::SHIFT, Key::Enter),
            Chord::key(Key::Space),
        ],
        name: "Choisir",
        tip: "Choisir (Entrée) ; Ctrl ou Maj ajoute",
        repeats: false,
    },
    Shortcut {
        action: Action::OpenMenu,
        chords: &[Chord::key(Key::Menu), Chord::new(Mods::SHIFT, Key::F10)],
        name: "Ouvrir le menu",
        tip: "Ouvrir le menu (Menu)",
        repeats: false,
    },
    Shortcut {
        action: Action::ZoomIn,
        chords: &[sign('+'), ctrl('+'), ctrl('=')],
        name: "Zoom avant",
        tip: "Zoom avant (+)",
        repeats: true,
    },
    Shortcut {
        action: Action::ZoomOut,
        chords: &[sign('-'), ctrl('-')],
        name: "Zoom arrière",
        tip: "Zoom arrière (-)",
        repeats: true,
    },
    Shortcut {
        action: Action::ZoomReset,
        chords: &[ctrl('0')],
        name: "Revenir à 100 %",
        tip: "Revenir à 100 % (Ctrl+0)",
        repeats: false,
    },
    Shortcut {
        action: Action::Fit,
        chords: &[ctrl('1')],
        name: "Tout voir",
        tip: "Tout voir (Ctrl+1)",
        repeats: false,
    },
    Shortcut {
        action: Action::Measures,
        chords: &[Chord::key(Key::F12)],
        name: "Mesures",
        tip: "Mesures (F12)",
        repeats: false,
    },
    Shortcut {
        action: Action::Cancel,
        chords: &[Chord::key(Key::Escape)],
        name: "Renoncer",
        tip: "Renoncer (Échap)",
        repeats: false,
    },
];

/// Ce que demande une touche. `None` si elle n'est pas dans la table.
pub fn find(typed: Chord) -> Option<&'static Shortcut> {
    ALL.iter()
        .find(|line| line.chords.iter().any(|chord| chord.matches(typed)))
}

/// La ligne d'une action, pour le bouton qui la fait aussi. `None` pour une action sans raccourci : il n'y en a aucune.
pub fn of(action: Action) -> Option<&'static Shortcut> {
    ALL.iter().find(|line| line.action == action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn action(mods: Mods, key: Key) -> Option<Action> {
        find(Chord::new(mods, key)).map(|line| line.action)
    }

    #[test]
    fn chaque_touche_ne_fait_qu_une_chose_et_chaque_bulle_la_dit() {
        let mut seen = HashSet::new();
        for line in ALL {
            assert!(!line.name.is_empty() && !line.chords.is_empty(), "{line:?}");
            assert!(line.tip.contains(&format!("({}", line.key())), "{line:?}");
            assert_eq!(of(line.action).unwrap().tip, line.tip);
            for chord in line.chords {
                assert!(seen.insert(*chord), "{chord:?}");
                assert_eq!(find(*chord).unwrap().action, line.action);
            }
        }
    }

    #[test]
    fn echap_vaut_avec_n_importe_quelle_touche_tenue() {
        for mods in [Mods::NONE, Mods::SHIFT, Mods::CTRL, Mods::ALT] {
            assert_eq!(action(mods, Key::Escape), Some(Action::Cancel));
        }
        // Les autres touches non.
        assert_eq!(action(Mods::CTRL, Key::Delete), None);
    }

    #[test]
    fn une_lettre_vaut_par_le_caractere_tape() {
        assert_eq!(action(Mods::NONE, Key::Char('v')), Some(Action::PickSelect));
        assert_eq!(action(Mods::SHIFT, Key::Char('V')), Some(Action::PickSelect));
        assert_eq!(action(Mods::SHIFT, Key::Char('+')), Some(Action::ZoomIn));
        assert_eq!(action(Mods::NONE, Key::Char('z')), None);
    }

    #[test]
    fn avec_ctrl_maj_change_une_lettre_mais_pas_un_chiffre() {
        assert_eq!(action(Mods::CTRL, Key::Char('z')), Some(Action::Undo));
        assert_eq!(action(CTRL_SHIFT, Key::Char('Z')), Some(Action::Redo));
        assert_eq!(action(CTRL_SHIFT, Key::Char('a')), None);
        assert_eq!(action(CTRL_SHIFT, Key::Char('0')), Some(Action::ZoomReset));
        assert_eq!(action(Mods::CTRL, Key::Char('=')), Some(Action::ZoomIn));
        // AltGr+0 écrit « @ » : ce n'est pas Ctrl+0.
        let alt_gr = Mods {
            alt: true,
            ..Mods::CTRL
        };
        assert_eq!(action(alt_gr, Key::Char('0')), None);
        // Maj+Suppr coupe, dans Windows : ce n'est pas Suppr.
        assert_eq!(action(Mods::SHIFT, Key::Delete), None);
    }
}
