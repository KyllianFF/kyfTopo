//! Les relations : un arc en tirets sous les câbles, et son mot.
//!
//! Le même arc qu'à l'écran. Ce n'est jamais un câble : ses données disent son genre, et aucune ne dit de support.

use super::{Data, Ink, Owner, Writer, ZOOM, datum, square};
use crate::to_drawio::Loss;
use kyf_layout::Drawing;
use kyf_layout::relations::words;
use kyf_model::one_line;
use kyf_scene::{Point, Rect, relation};

/// Longueur d'un tiret, puis d'un vide, dans l'unité du plan.
pub const DASH: (f64, f64) = relation::DASH;
/// Épaisseur du trait.
pub const LINE: f64 = relation::Ink::PLAIN.line;

/// Un arc, collé à ses deux équipements.
pub struct Arc<'w> {
    /// Son rang sur sa page.
    pub rank: usize,
    /// Le rang de ses deux équipements, et leur place.
    pub ends: [(usize, Rect); 2],
    /// Son début, le point qui le courbe, et sa fin.
    pub curve: [Point; 3],
    /// Vrai pour chaque bout qui porte une flèche.
    pub arrows: [bool; 2],
    pub data: &'w Data,
}

impl<I: Ink> Writer<'_, I> {
    /// Toutes celles du document : qui n'en veut pas les retire avant.
    pub(super) fn relations(&mut self, drawing: &Drawing) {
        let (document, mut waiting) = (self.document, 0);
        for (rank, own) in drawing.scene.relations.iter().enumerate() {
            if self.is_full() {
                return;
            }
            let Some(placed) = self.view.relation(own) else {
                continue;
            };
            let [Some(a), Some(b)] = own
                .ends
                .map(|end| Some((end, square(document.devices().get(end)?))))
            else {
                continue;
            };
            let mut all = own
                .relations
                .iter()
                .filter_map(|rank| document.relations().get(*rank));
            let mut data = Data::new();
            match (all.next(), own.relations.len()) {
                (Some(only), 1) => {
                    datum(&mut data, "genre", Some(words::kind(only.kind)));
                    datum(&mut data, "nom", Some(&one_line(&only.name)));
                    datum(&mut data, "statut", words::status(only.status));
                }
                (_, count) => datum(&mut data, "genre", Some(&format!("{count} relations"))),
            }
            let curve = placed.curve.map(|point| self.view.to_plan(point));
            self.ink.relation(&Arc {
                rank,
                ends: [a, b],
                curve,
                arrows: own.arrows,
                data: &data,
            });
            match own.word.as_ref().filter(|word| word.shows(ZOOM)) {
                Some(word) => self.label(Owner::Relation(rank), word, &curve),
                None => waiting += 1,
            }
        }
        self.report.add(Loss::WaitingLabel, waiting);
    }
}
