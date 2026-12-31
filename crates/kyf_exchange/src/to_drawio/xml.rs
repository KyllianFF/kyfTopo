//! De quoi écrire du XML et des styles draw.io, sans jamais en sortir.

use kyf_scene::Point;
use kyf_scene::theme::Rgb;
use std::fmt::{self, Display, Write as _};

/// Un texte dans un attribut : rien n'y passe pour une balise, ni ne le ferme. Un caractère interdit en XML devient une espace.
pub struct Escaped<'a>(pub &'a str);

impl Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for one in self.0.chars() {
            match one {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '"' => f.write_str("&quot;")?,
                '\u{fffe}' | '\u{ffff}' => f.write_char(' ')?,
                one if one.is_control() => f.write_char(' ')?,
                one => f.write_char(one)?,
            }
        }
        Ok(())
    }
}

/// Un nombre au millième, sans zéro négatif.
#[derive(Clone, Copy)]
pub struct Number(pub f64);

impl Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", (self.0 * 1_000.0).round() / 1_000.0 + 0.0)
    }
}

/// `x="1" y="2"`.
pub struct At(pub Point);

impl Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "x=\"{}\" y=\"{}\"", Number(self.0.x), Number(self.0.y))
    }
}

/// `#rrggbb`.
pub struct Color(pub Rgb);

impl Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Un style draw.io : des mots, puis des clés et leurs valeurs, chacun suivi d'un point-virgule. Aucun texte du schéma n'y entre.
#[derive(Clone, Debug, Default)]
pub struct Style(String);

impl Style {
    /// Commence par ce style, écrit d'avance.
    pub fn new(start: &str) -> Self {
        Self(start.to_owned())
    }

    /// Ajoute une clé.
    pub fn with(mut self, key: &str, value: impl Display) -> Self {
        // Écrire dans une chaîne n'échoue jamais.
        let _ = write!(self.0, "{key}={value};");
        self
    }
}

impl Display for Style {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Un attribut, s'il a une valeur.
pub fn attribute(out: &mut String, name: &str, value: Option<&str>) {
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        let _ = write!(out, " {name}=\"{}\"", Escaped(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_texte_ne_sort_jamais_de_son_attribut() {
        let mut out = String::new();
        attribute(&mut out, "a", Some("\"/><script>&\u{0}\u{ffff}\né"));
        attribute(&mut out, "b", Some(""));
        attribute(&mut out, "c", None);
        assert_eq!(out, " a=\"&quot;/&gt;&lt;script&gt;&amp;   é\"");
    }

    #[test]
    fn un_nombre_est_court_et_sans_zero_negatif() {
        let texts = [-0.0, -0.0001, 1.0, 2.5, 1.0 / 3.0, -1234.5678].map(|value| Number(value).to_string());
        assert_eq!(texts, ["0", "0", "1", "2.5", "0.333", "-1234.568"]);
    }
}
