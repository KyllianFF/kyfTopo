//! Ce que montre une page, sans dire comment : un titre, des blocs, des boutons, et l'état du plan à gauche. Les deux programmes remplissent
//! la même feuille ; `view` la dessine.

use crate::trail::below;
use kyf_ui::widgets::{Glyph, Look};
use std::path::Path;

/// Une page. `A` : ce que font ses boutons.
#[derive(Clone, Debug)]
pub struct Sheet<A> {
    /// Le signe de kyfTopo, au-dessus du titre.
    pub has_sign: bool,
    /// Un dessin devant le titre.
    pub glyph: Option<(Glyph, Tone)>,
    /// L'avancement, en grand.
    pub percent: Option<u8>,
    /// Le titre.
    pub title: String,
    /// Ce qui suit.
    pub blocks: Vec<Block<A>>,
    /// Les boutons, de gauche à droite.
    pub presses: Vec<Press<A>>,
    /// Le plan.
    pub plan: Plan,
    /// La version écrite sous le plan.
    pub version: String,
    /// Ce que dit le lecteur d'écran quand la page change.
    pub said: String,
    /// Le rang du bloc qui dit un échec arrivé sans changer de page : il vient sous les yeux.
    pub trouble: Option<usize>,
}

/// Une couleur, par son sens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// À savoir avant de continuer.
    Warning,
    /// Un échec.
    Alert,
    /// On attend.
    Plain,
}

/// Un morceau de phrase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word<A> {
    /// Ordinaire.
    Plain(String),
    /// En gras.
    Strong(String),
    /// Un chemin ou un nom de fichier.
    Mono(String),
    /// Un lien. Le nom lu, s'il en faut un autre que le texte.
    Link(String, A),
}

/// Ce qu'une page empile.
#[derive(Clone, Debug)]
pub enum Block<A> {
    /// Une phrase.
    Text(Vec<Word<A>>),
    /// Une phrase, plus pâle.
    Soft(Vec<Word<A>>),
    /// Un titre de partie, et un lien à droite.
    Head(String, Option<(String, A)>),
    /// Un nom et sa valeur par ligne.
    Rows(Vec<(String, Vec<Word<A>>)>),
    /// Un trait.
    Rule,
    /// Un chemin dans un cadre, et ce qui ne va pas.
    Folder(String, Option<String>),
    /// Des cases, côte à côte si elles tiennent.
    Checks(Vec<Check<A>>),
    /// Les étapes.
    Steps(Vec<(String, State)>),
    /// Un bandeau.
    Strip(Glyph, Tone, Vec<Word<A>>),
    /// Un long texte, tel quel.
    Long(&'static str),
}

/// Une case à cocher.
#[derive(Clone, Debug)]
pub struct Check<A> {
    /// Son texte.
    pub name: String,
    /// Ce qu'elle fait, en plus petit.
    pub note: Option<String>,
    /// Cochée.
    pub is_on: bool,
    /// Écrite en gras.
    pub is_strong: bool,
    /// Ce qu'elle demande.
    pub act: A,
}

/// Où en est une étape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Finie.
    Done,
    /// En cours.
    Now,
    /// À venir.
    Next,
}

/// Un bouton du bas.
#[derive(Clone, Debug)]
pub struct Press<A> {
    /// Son texte.
    pub name: &'static str,
    /// Son allure.
    pub look: Look,
    /// Son dessin.
    pub glyph: Option<Glyph>,
    /// Ce qu'il fait.
    pub act: A,
    /// Pourquoi il ne sert pas pour l'instant.
    pub why_not: Option<&'static str>,
    /// Il prend le clavier quand la page arrive.
    pub is_first: bool,
}

/// Ce que montre le plan.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// Câblé à ce point, de 0 à 1 : l'installation avance, ou le retrait recule.
    Wired(f32),
    /// Une version est en place, et marche.
    InPlace,
    /// Il ne reste que les schémas de l'utilisateur : quelques noms, et le dossier du premier.
    Files(Vec<String>, String),
}

impl<A> Sheet<A> {
    /// Une page sans rien d'autre que son titre.
    pub fn new(title: impl Into<String>, plan: Plan, version: impl ToString) -> Self {
        let title = title.into();
        Self {
            has_sign: false,
            glyph: None,
            percent: None,
            said: title.clone(),
            trouble: None,
            title,
            blocks: Vec::new(),
            presses: Vec::new(),
            plan,
            version: version.to_string(),
        }
    }

    /// Un échec qui ne change pas la page : il se montre, et il se dit.
    pub fn trouble(mut self, what: &str, next: Word<A>) -> Self {
        self.said = format!("{}. {what}", self.title);
        self.trouble = Some(self.blocks.len());
        let words = vec![Word::Strong(format!("{what} ")), next];
        self.block(Block::Strip(Glyph::Warning, Tone::Warning, words))
    }

    /// Le signe de kyfTopo au-dessus du titre.
    pub fn signed(mut self) -> Self {
        self.has_sign = true;
        self
    }

    /// Un dessin devant le titre.
    pub fn with(mut self, glyph: Glyph, tone: Tone) -> Self {
        self.glyph = Some((glyph, tone));
        self
    }

    /// Ajoute un bloc.
    pub fn block(mut self, block: Block<A>) -> Self {
        self.blocks.push(block);
        self
    }

    /// Ajoute une phrase.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.block(Block::Text(plain(text)))
    }

    /// Ajoute un bouton.
    pub fn press(mut self, press: Press<A>) -> Self {
        self.presses.push(press);
        self
    }
}

impl<A> Press<A> {
    /// Un bouton cerné.
    pub fn new(name: &'static str, act: A) -> Self {
        Self {
            name,
            look: Look::Framed,
            glyph: None,
            act,
            why_not: None,
            is_first: false,
        }
    }

    /// Le bouton principal : plein, et le premier au clavier.
    pub fn main(name: &'static str, act: A) -> Self {
        Self {
            look: Look::Primary,
            is_first: true,
            ..Self::new(name, act)
        }
    }

    /// Un bouton discret, à part des autres, au bord gauche.
    pub fn aside(name: &'static str, act: A) -> Self {
        Self {
            look: Look::Bare,
            ..Self::new(name, act)
        }
    }

    /// Ajoute un dessin.
    pub fn with(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Il ne sert pas, pour cette raison.
    pub fn because(mut self, why: Option<&'static str>) -> Self {
        self.why_not = why;
        self
    }
}

/// Une phrase sans rien de particulier.
pub fn plain<A>(text: impl Into<String>) -> Vec<Word<A>> {
    vec![Word::Plain(text.into())]
}

/// Une taille, comme Windows l'écrit. Arrondie au-dessus : on n'annonce jamais moins que ce qu'il faut.
pub fn size(bytes: u64) -> String {
    const MEGA: u64 = 1 << 20;
    match bytes.div_ceil(MEGA) {
        0 | 1 => "1 Mo".to_owned(),
        mega if mega < 1024 => format!("{mega} Mo"),
        mega => {
            let tenths = (mega * 10).div_ceil(1024);
            match tenths % 10 {
                0 => format!("{} Go", tenths / 10),
                rest => format!("{},{rest} Go", tenths / 10),
            }
        }
    }
}

/// Un dossier sans le nom du compte : ce qui se montre peut se photographier. `local` et `profile` : ceux de Windows.
pub fn shown(folder: &Path, local: Option<&Path>, profile: Option<&Path>) -> String {
    let text = folder.to_string_lossy();
    let known = [(local, r"%LOCALAPPDATA%"), (profile, r"%USERPROFILE%")];
    for (place, name) in known {
        match place.and_then(|place| below(&text, &place.to_string_lossy())) {
            Some("") => return name.to_owned(),
            Some(rest) => return format!(r"{name}\{rest}"),
            None => {}
        }
    }
    text.into_owned()
}

/// « Installation » : la première lettre d'une phrase.
pub(crate) fn capital(text: &str) -> String {
    let mut signs = text.chars();
    signs
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(signs).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_taille_se_lit_et_s_arrondit_au_dessus() {
        for (bytes, text) in [
            (0, "1 Mo"),
            (1, "1 Mo"),
            (24 << 20, "24 Mo"),
            ((24 << 20) + 1, "25 Mo"),
            (1 << 30, "1 Go"),
            ((1 << 30) + 1, "1,1 Go"),
            (3 << 29, "1,5 Go"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }

    #[test]
    fn un_dossier_se_montre_sans_le_nom_du_compte() {
        let (local, profile) = (
            Path::new(r"C:\Users\Compte\AppData\Local"),
            Path::new(r"C:\Users\Compte"),
        );
        for (folder, text) in [
            (
                r"C:\Users\Compte\AppData\Local\Programs\kyfTopo",
                r"%LOCALAPPDATA%\Programs\kyfTopo",
            ),
            (r"C:\Users\Compte\Outils", r"%USERPROFILE%\Outils"),
            (r"D:\Outils", r"D:\Outils"),
            (r"C:\Users\Compte", "%USERPROFILE%"),
            // Windows ne distingue ni les barres, ni les majuscules.
            (r"c:/users/COMPTE/Outils\été", r"%USERPROFILE%\Outils\été"),
            (r"\\?\C:\Users\Compte\Outils", r"%USERPROFILE%\Outils"),
            // Un autre dossier, dont le nom commence pareil.
            (r"C:\Users\Compte2\Outils", r"C:\Users\Compte2\Outils"),
        ] {
            assert_eq!(shown(Path::new(folder), Some(local), Some(profile)), text);
        }
    }
}
