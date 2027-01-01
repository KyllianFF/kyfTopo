//! Les points que l'on ne veut plus voir. Ils restent dans le fichier, donc pour tous ceux qui l'ouvrent, et s'annulent.
//!
//! **Quand un point ignoré revient.** Dans le doute, il revient : mieux vaut un point à ignorer de nouveau qu'une panne cachée. Ce qui
//! s'écrit dit donc la règle, les objets, et une empreinte de ce qui la faisait parler :
//! - une adresse en double : l'adresse, et chaque endroit où elle est écrite. Une autre adresse, ou un équipement de plus : il revient ;
//! - des VLAN différents : ce que dit chaque bout. Un numéro qui change : il revient ;
//! - une négociation : celle de chaque bout ;
//! - un point unique de panne : combien d'équipements elle coupe. Il revient quand elle en coupe plus, pas quand elle en coupe moins.
//!
//! Renommer, déplacer, ranger ou changer de page ne le fait pas revenir.
//!
//! L'empreinte tient en un nombre : elle ne montre ni nom, ni adresse. Une adresse pourrait pourtant s'y retrouver en les essayant
//! toutes : un export masqué l'enlève, voir [`bare`], et ses points reviennent.
//!
//! **Ce qui reste.** Un objet supprimé laisse sa ligne, que rien ne montre : l'annuler le rend ignoré comme avant. Le prochain
//! changement de la liste l'enlève. Les règles que cette version ne connaît pas restent telles quelles.

use super::{Finding, Review, Rule};
use crate::plan::Version;
use crate::texts::{Notice, count};
use kyf_edit::Command;
use kyf_model::{Cited, Document, Ignored, MAX_CITED, MAX_IGNORED, ObjectId};
use std::collections::HashSet;

/// Le bouton d'un point.
pub const IGNORE: &str = "Ignorer";
/// Celui d'un point ignoré.
pub const RESUME: &str = "Rétablir";
/// Ce qui sépare la règle de son empreinte.
const MARK: char = ':';

/// Ce qui fait parler une règle.
#[derive(Clone, Copy)]
pub(super) enum Cause<'a> {
    /// Le point est le même tant que ce texte est le même.
    Same(&'a str),
    /// Il est le même tant que ce nombre ne grandit pas.
    AtMost(usize),
}

/// Le nom d'une règle dans le fichier. Il ne change jamais.
const fn key(rule: Rule) -> &'static str {
    match rule {
        Rule::SinglePoint => "panne",
        Rule::VlanMismatch => "vlan",
        Rule::SameAddress => "adresse",
        Rule::Negotiation => "negociation",
    }
}

const RULES: [Rule; 4] = [
    Rule::SinglePoint,
    Rule::VlanMismatch,
    Rule::SameAddress,
    Rule::Negotiation,
];

/// Ce qui s'écrit d'un point si on l'ignore.
pub(super) fn point(rule: Rule, mut objects: Vec<Cited>, cause: Cause<'_>) -> Ignored {
    objects.sort_unstable_by(|a, b| (&a.object, &a.port).cmp(&(&b.object, &b.port)));
    let mark = match cause {
        Cause::AtMost(number) => number.to_string(),
        Cause::Same(text) => {
            let mut print = Print::default();
            print.add(text);
            // Ceux qui ne tiennent pas dans le fichier comptent aussi.
            for own in objects.iter().skip(MAX_CITED) {
                print.add(own.object.as_str());
                print.add(own.port.as_ref().map_or("", ObjectId::as_str));
            }
            format!("{:016x}", print.0)
        }
    };
    objects.truncate(MAX_CITED);
    Ignored {
        rule: format!("{}{MARK}{mark}", key(rule)),
        objects,
    }
}

/// Une empreinte FNV-1a : la même d'une version à l'autre, ce que la bibliothèque standard ne promet pas de la sienne.
struct Print(u64);

impl Default for Print {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Print {
    fn add(&mut self, text: &str) {
        // Ce qui suit un texte ne se confond pas avec sa fin.
        for byte in text.bytes().chain([0xff]) {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// La règle sans son empreinte, pour un export masqué.
pub fn bare(rule: &str) -> &str {
    match read(rule) {
        Some((rule, _)) => key(rule),
        None => rule,
    }
}

/// Vrai si cette règle est une de celles d'ici.
pub fn is_known(rule: &str) -> bool {
    read(rule).is_some()
}

/// Une règle d'ici, et son empreinte.
fn read(rule: &str) -> Option<(Rule, &str)> {
    let (name, mark) = rule.split_once(MARK).unwrap_or((rule, ""));
    let rule = RULES.into_iter().find(|rule| key(*rule) == name)?;
    Some((rule, mark))
}

/// Vrai si cette ligne du fichier parle de ce point, quelle que soit son empreinte.
fn is_about(own: &Ignored, point: &Ignored) -> bool {
    let rule = |own: &Ignored| read(&own.rule).map(|(rule, _)| rule);
    rule(own).is_some() && rule(own) == rule(point) && is_same_list(&own.objects, &point.objects)
}

/// Les mêmes objets, dans quelque ordre que le fichier les range.
fn is_same_list(a: &[Cited], b: &[Cited]) -> bool {
    a == b || a.len() == b.len() && a.iter().collect::<HashSet<_>>() == b.iter().collect::<HashSet<_>>()
}

/// Vrai si cette ligne du fichier tait ce point.
fn hides(own: &Ignored, point: &Ignored) -> bool {
    if !is_about(own, point) {
        return false;
    }
    let marks = read(&own.rule).zip(read(&point.rule));
    marks.is_some_and(|((rule, noted), (_, now))| match rule {
        Rule::SinglePoint => noted
            .parse::<usize>()
            .ok()
            .zip(now.parse::<usize>().ok())
            .is_some_and(|(noted, now)| now <= noted),
        Rule::VlanMismatch | Rule::SameAddress | Rule::Negotiation => !noted.is_empty() && noted == now,
    })
}

impl Review {
    /// Range ses points : ceux que le schéma ignore à part, les autres dans la liste. Rend `None` si tout est déjà à sa place. Rien ne
    /// se recalcule : ce qui vient d'être ignoré quitte la liste aussitôt.
    pub fn sorted_out(&self, ignored: &[Ignored]) -> Option<Self> {
        let is_hidden = |finding: &Finding| ignored.iter().any(|own| hides(own, &finding.point));
        if self.ignored.iter().all(is_hidden) && !self.findings.iter().any(is_hidden) {
            return None;
        }
        let mut all: Vec<Finding> = self.findings.iter().chain(&self.ignored).cloned().collect();
        all.sort_by_key(|finding| finding.rank);
        let (ignored, findings) = all.into_iter().partition(is_hidden);
        Some(Self {
            findings,
            ignored,
            unsaid: self.unsaid.clone(),
            ..*self
        })
    }
}

/// Ce qui ignore ce point.
pub fn ignore(document: &Document, finding: &Finding) -> Command {
    let mut all = without(document, finding);
    all.push(finding.point.clone());
    Command::SetIgnored(all)
}

/// Ce qui le reprend.
pub fn resume(document: &Document, finding: &Finding) -> Command {
    Command::SetIgnored(without(document, finding))
}

/// Les lignes du fichier, sans celle de ce point ni celles dont un objet n'est plus là.
fn without(document: &Document, finding: &Finding) -> Vec<Ignored> {
    let ids = document.links().iter().map(|own| &own.id);
    let ids = ids.chain(document.aggregates().iter().map(|own| &own.id));
    let ids: HashSet<&ObjectId> = ids.collect();
    let is_there = |own: &Cited| match (document.device(&own.object), &own.port) {
        (Some(device), Some(port)) => device.interfaces.iter().any(|known| known.id == *port),
        (Some(_), None) => true,
        (None, _) => ids.contains(&own.object),
    };
    let mut all = document.ignored().to_vec();
    // Une règle inconnue parle peut-être d'objets que cette version ne connaît pas non plus.
    all.retain(|own| {
        read(&own.rule).is_none() || !is_about(own, &finding.point) && own.objects.iter().all(is_there)
    });
    all
}

/// Le titre de leur groupe : « Ignorés (2) ».
pub fn title(points: usize) -> String {
    format!("Ignorés ({})", count(points))
}

/// Quand il ne reste que des points ignorés.
pub const NOTHING_ELSE: &str = "Rien d'autre à vérifier.";

/// Un point vient d'être ignoré.
pub fn done(now: Version) -> Notice {
    Notice {
        undoes: Some(now),
        ..crate::texts::plain("Point ignoré. Il reste dans « Ignorés », en bas de la revue.".to_owned())
    }
}

/// Le schéma n'en garde pas plus.
pub(crate) fn too_many() -> String {
    format!(
        "Un schéma garde {} points ignorés au plus. Rétablissez-en un d'abord.",
        count(MAX_IGNORED)
    )
}

/// Un bouton, pour un lecteur d'écran : il dit de quel point il parle.
pub fn spoken(button: &str, finding: &Finding) -> String {
    format!("{button} : {}", finding.title)
}
