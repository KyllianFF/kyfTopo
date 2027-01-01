//! Plusieurs pages dans un même dessin.
//!
//! Chaque page se dessine comme si elle était seule. Ce qui est sur plusieurs, lui, ne se compte qu'une fois : un équipement dont on tait
//! l'adresse la tait partout.

use super::cells::only_end;
use super::{Loss, Options, Place, Report, leaks};
use kyf_layout::Layout;
use kyf_model::{Document, ObjectId, one_line};
use kyf_scene::theme::Theme;
use std::collections::HashSet;

/// Une page à écrire.
#[derive(Clone, Copy)]
pub struct Sheet<'a> {
    /// Ce qu'elle montre : voir [`Document::on_page`]. Ce qui doit être masqué l'est déjà.
    pub document: &'a Document,
    /// Son tracé, celui de l'écran.
    pub layout: &'a Layout,
    /// Son identifiant dans le schéma : les renvois des autres pages la retrouvent ainsi.
    pub id: &'a ObjectId,
    /// Son nom, tel que l'écran le dit.
    pub name: &'a str,
}

/// Les choix d'un dessin de plusieurs pages. Rien ne s'y masque : qui masque le fait avant de prendre les pages, car un renvoi dit un
/// équipement d'une autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Les couleurs, fond compris.
    pub theme: Theme,
    /// Écrit les VLAN et leurs noms sous chaque plan.
    pub legend: bool,
}

impl Look {
    pub(crate) fn options(self) -> Options {
        Options {
            theme: self.theme,
            legend: self.legend,
            hide_names: false,
            hide_addresses: false,
        }
    }
}

/// Les pages d'un fichier, dans leur ordre : où mène un renvoi.
pub struct Book {
    pages: Vec<(ObjectId, String)>,
}

impl Book {
    pub fn new(sheets: &[Sheet]) -> Self {
        let pages = sheets
            .iter()
            .map(|sheet| (sheet.id.clone(), one_line(sheet.name)));
        Self {
            pages: pages.collect(),
        }
    }

    /// Le rang de cette page, à partir de 0.
    pub fn rank(&self, id: &ObjectId) -> Option<usize> {
        self.pages.iter().position(|(own, _)| own == id)
    }

    /// Le nom de la page de ce rang.
    pub fn name(&self, rank: usize) -> String {
        self.pages
            .get(rank)
            .map_or_else(String::new, |(_, name)| name.clone())
    }
}

/// Ce que les pages d'avant ont déjà dit.
#[derive(Default)]
pub struct Seen {
    pub devices: HashSet<ObjectId>,
    /// Ceux qui sont revenus sur une autre page.
    pub again: HashSet<ObjectId>,
    /// Les ports nommés.
    pub ports: HashSet<(ObjectId, ObjectId)>,
    pub aggregates: HashSet<ObjectId>,
    /// Les câbles dessinés en entier.
    pub links: HashSet<ObjectId>,
    /// Les câbles des renvois.
    pub exits: HashSet<ObjectId>,
    /// Vrai si une page a déjà parlé des VLAN.
    pub vlans: bool,
    /// Combien en tait un fichier dont aucune page n'en parle.
    pub unsaid_vlans: usize,
}

/// Ce que l'on sait après une page, et que la suivante complète.
#[derive(Default)]
pub struct Past {
    pub report: Report,
    pub seen: Seen,
}

impl Past {
    /// Le compte rendu du fichier, une fois toutes ses pages écrites.
    pub fn finish(mut self) -> Report {
        let seen = &self.seen;
        let unsaid = if seen.vlans { 0 } else { seen.unsaid_vlans };
        self.report.add(Loss::VlanOff, unsaid);
        // Un câble qu'une autre page dessine en entier n'a rien perdu.
        self.report
            .add(Loss::Exit, seen.exits.difference(&seen.links).count());
        self.report.add(Loss::SharedDevice, seen.again.len());
        self.report
    }
}

/// Les textes libres que ces pages montreront, et où ; les mêmes dans un dessin Visio. Un objet dessiné sur plusieurs pages n'y est
/// qu'une fois. Le titre du schéma n'y est pas : chaque page porte son propre nom.
pub fn texts_of<'a>(sheets: &[Sheet<'a>], look: Look) -> Vec<(Place, &'a str)> {
    let options = look.options();
    let mut told = leaks::Told::default();
    let mut all = Vec::new();
    for sheet in sheets {
        all.push((Place::PageName, sheet.name));
        all.extend(told.texts(sheet.document, sheet.layout, &options));
    }
    let mut pages = HashSet::new();
    for beyond in sheets.iter().filter_map(|sheet| sheet.document.beyond()) {
        for lead in &beyond.leads {
            let other = only_end(lead).filter(|id| told.devices.insert(*id));
            let other = other.and_then(|id| beyond.document.device(id));
            all.extend(other.map(|other| (Place::DeviceName, &*other.name)));
            if sheets.iter().all(|sheet| *sheet.id != lead.page.id) && pages.insert(&lead.page.id) {
                all.push((Place::PageName, &lead.page.name));
            }
        }
    }
    all
}
