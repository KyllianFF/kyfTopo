//! Ce qu'une page laisse voir des autres : ses câbles dont un seul bout y est.

use super::{Device, Document, Link, ObjectId, Page, Position, Sizes};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Les câbles d'un équipement qui mènent à une même page.
#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    /// L'équipement d'où ils partent.
    pub device: ObjectId,
    /// La page où ils mènent : la première où les deux bouts sont, sinon la première où est l'autre bout.
    pub page: Page,
    /// Leurs rangs dans les câbles de [`Beyond::document`]. Jamais vide.
    pub links: Vec<usize>,
    /// Les équipements de l'autre bout, chacun une fois. Jamais vide.
    pub others: Vec<ObjectId>,
}

/// Les câbles qui quittent une page, et de quoi les dire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beyond {
    /// Ces câbles et leurs deux bouts, sans place ni tracé.
    pub document: Document,
    /// Par équipement, puis par page.
    pub leads: Vec<Lead>,
}

impl Document {
    /// Les câbles qui quittent cette page. `None` pour un document entier, et pour une page que rien ne quitte.
    pub fn beyond(&self) -> Option<&Beyond> {
        self.beyond.as_deref()
    }

    /// `links` : les câbles du document dont un seul bout est dans `index`, les équipements de la page.
    pub(super) fn leaving(&self, links: &[&Link], index: &HashMap<ObjectId, usize>) -> Option<Arc<Beyond>> {
        let mut leads: BTreeMap<(usize, usize), Lead> = BTreeMap::new();
        let mut own: Vec<Link> = Vec::new();
        for link in links {
            let (here, there) = if index.contains_key(&link.a.device) {
                (&link.a.device, &link.b.device)
            } else {
                (&link.b.device, &link.a.device)
            };
            let (Some(rank), Some(from), Some(to)) = (index.get(here), self.device(here), self.device(there))
            else {
                continue;
            };
            let both = self
                .pages_of(to)
                .filter(|page| self.place_on(from, *page).is_some())
                .min();
            let Some(page) = both.or_else(|| self.pages_of(to).min()) else {
                continue;
            };
            let Some(name) = self.pages().get(page) else {
                continue;
            };
            let lead = leads.entry((*rank, page)).or_insert_with(|| Lead {
                device: here.clone(),
                page: name.clone(),
                links: Vec::new(),
                others: Vec::new(),
            });
            lead.links.push(own.len());
            if !lead.others.contains(there) {
                lead.others.push(there.clone());
            }
            own.push(Link {
                page: None,
                waypoints: Vec::new(),
                landing: None,
                bend: None,
                elsewhere: Vec::new(),
                details: None,
                ..(*link).clone()
            });
        }
        if leads.is_empty() {
            return None;
        }
        let mut ends = HashMap::new();
        let mut devices: Vec<Device> = Vec::new();
        for id in own.iter().flat_map(|link| [&link.a.device, &link.b.device]) {
            let Some(device) = self.device(id).filter(|_| !ends.contains_key(id)) else {
                continue;
            };
            ends.insert(id.clone(), devices.len());
            devices.push(Device {
                position: Position::default(),
                page: None,
                elsewhere: Vec::new(),
                details: None,
                ..device.clone()
            });
        }
        let aggregates = self.aggregates.iter();
        let aggregates = aggregates.filter(|aggregate| ends.contains_key(&aggregate.device));
        let document = Self {
            aggregates: aggregates.cloned().collect(),
            vlans: self.vlans.clone(),
            labels: self.labels,
            devices,
            links: own,
            index: ends,
            sizes: Sizes::default(),
            ..Self::default()
        };
        let leads = leads.into_values().collect();
        Some(Arc::new(Beyond { document, leads }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{End, Medium, Presence};

    fn id(text: &str) -> ObjectId {
        ObjectId::new(text)
    }

    fn page(name: &str) -> Page {
        Page {
            id: id(name),
            name: format!("Page {name}"),
        }
    }

    fn device(name: &str, home: &str, others: &[&str]) -> Device {
        let places = others.iter().map(|page| Presence {
            page: id(page),
            position: Position::default(),
        });
        Device {
            page: Some(id(home)),
            elsewhere: places.collect(),
            ..Device::new(id(name), "switch", name, Position::default())
        }
    }

    fn link(a: &str, b: &str) -> Link {
        let name = ObjectId::new(format!("{a}-{b}"));
        Link::new(name, End::from(id(a)), End::from(id(b)), Medium::Copper)
    }

    fn document(devices: Vec<Device>, links: Vec<Link>) -> Arc<Document> {
        let pages = ["1", "2", "3"].map(page).to_vec();
        Arc::new(Document::paged("Essai", pages, devices, links).unwrap())
    }

    fn leads(document: &Arc<Document>, page: usize) -> Vec<(String, String, usize, Vec<String>)> {
        let sheet = document.on_page(page);
        let leads = sheet.beyond().map_or(&[][..], |beyond| &beyond.leads);
        let text = |id: &ObjectId| id.as_str().to_owned();
        leads
            .iter()
            .map(|lead| {
                let others = lead.others.iter().map(text).collect();
                (text(&lead.device), text(&lead.page.id), lead.links.len(), others)
            })
            .collect()
    }

    #[test]
    fn un_renvoi_par_equipement_et_par_page_visee() {
        let all = document(
            vec![
                device("coeur", "1", &[]),
                device("acces", "2", &["1"]),
                device("pc1", "2", &[]),
                device("pc2", "2", &[]),
                device("nas", "3", &[]),
            ],
            vec![
                link("coeur", "acces"),
                link("acces", "pc1"),
                link("pc2", "acces"),
                link("acces", "pc1"),
                link("nas", "coeur"),
            ]
            .into_iter()
            .enumerate()
            .map(|(rank, link)| Link {
                id: ObjectId::new(format!("l{rank}")),
                ..link
            })
            .collect(),
        );
        let own = |text: &str| text.to_owned();
        assert_eq!(
            leads(&all, 0),
            [
                (own("coeur"), own("3"), 1, vec![own("nas")]),
                (own("acces"), own("2"), 3, vec![own("pc1"), own("pc2")]),
            ]
        );
        // Les deux bouts sont sur la première : c'est elle qui montre le câble, même si le cœur n'est que là.
        assert_eq!(leads(&all, 1), [(own("acces"), own("1"), 1, vec![own("coeur")])]);
        assert_eq!(leads(&all, 2), [(own("nas"), own("1"), 1, vec![own("coeur")])]);
        assert!(all.beyond().is_none());
    }

    /// Une page change quand ce que disent ses renvois change, et seulement alors.
    #[test]
    fn un_nom_d_une_autre_page_change_le_renvoi_et_pas_une_place() {
        let build = |name: &str, x: f64| {
            let mut other = device("b", "2", &[]);
            name.clone_into(&mut other.name);
            other.position.x = x;
            document(vec![device("a", "1", &[]), other], vec![link("a", "b")])
        };
        let first = build("SW-2", 0.0).on_page(0);
        assert_eq!(first, build("SW-2", 500.0).on_page(0));
        assert_ne!(first, build("SW-3", 0.0).on_page(0));
    }
}
