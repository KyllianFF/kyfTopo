//! Les pages lues, réunies en un seul schéma.

use super::page::Read;
use super::{Import, ImportError, Page, Reason, Report};
use kyf_model::{
    Area, CableShape, Cabling, Device, Document, Link, MAX_VLANS, Note, ObjectId, Page as Sheet, Vlan, VlanId,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Ce que donnent les pages lues jusqu'ici. Leurs identifiants ne se répètent pas de l'une à l'autre.
#[derive(Default)]
pub struct Gathered {
    sheets: Vec<Sheet>,
    pages: Vec<Page>,
    devices: Vec<Device>,
    links: Vec<Link>,
    areas: Vec<Area>,
    notes: Vec<Note>,
    vlans: Vec<Vlan>,
    /// Où est chaque VLAN dans cette liste.
    numbers: HashMap<VlanId, usize>,
    /// Les pages qui ne se lisent pas, et pourquoi la première ne se lit pas.
    skipped: Vec<String>,
    refused: Option<ImportError>,
}

impl Gathered {
    /// Ajoute une page. `number` : son rang dans le fichier, à partir de 1.
    pub fn add(&mut self, number: usize, mut read: Read) {
        let id = ObjectId::new(format!("p{number}"));
        let page = Some(&id);
        self.devices.extend(read.devices.into_iter().map(|device| Device {
            page: page.cloned(),
            ..device
        }));
        self.links.extend(read.links.into_iter().map(|link| Link {
            page: page.cloned(),
            ..link
        }));
        self.areas.extend(read.areas.into_iter().map(|area| Area {
            page: page.cloned(),
            ..area
        }));
        self.notes.extend(read.notes.into_iter().map(|note| Note {
            page: page.cloned(),
            ..note
        }));
        let mut vlans = Vec::with_capacity(read.vlans.len());
        for vlan in read.vlans {
            vlans.extend(self.vlan(vlan, &mut read.report));
        }
        self.pages.push(Page {
            name: read.name.clone(),
            report: read.report,
            vlans,
        });
        self.sheets.push(Sheet { id, name: read.name });
    }

    /// Un VLAN nommé par une page. Le même numéro n'en fait qu'un pour tout le schéma, sous le premier nom lu.
    fn vlan(&mut self, vlan: Vlan, report: &mut Report) -> Option<ObjectId> {
        if let Some(own) = self
            .numbers
            .get(&vlan.number)
            .and_then(|rank| self.vlans.get_mut(*rank))
        {
            own.color = own.color.or(vlan.color);
            if own.name != vlan.name {
                let said = || format!("{} {}", vlan.number, vlan.name);
                report.add(Reason::OtherVlanName, said, None, None);
            }
            return Some(own.id.clone());
        }
        if self.vlans.len() >= MAX_VLANS {
            report.add(Reason::UnreadVlan, || vlan.name.clone(), None, None);
            return None;
        }
        let id = vlan.id.clone();
        self.numbers.insert(vlan.number, self.vlans.len());
        self.vlans.push(vlan);
        Some(id)
    }

    /// Passe une page qui ne se lit pas, et retient son nom.
    ///
    /// # Errors
    /// Ce qui vaut pour tout le fichier : il est piégé, trop gros, ou la lecture est arrêtée.
    pub fn skip(&mut self, name: String, error: ImportError) -> Result<(), ImportError> {
        if !matches!(
            error,
            ImportError::BrokenPage(_) | ImportError::Unreadable { page: Some(_), .. }
        ) {
            return Err(error);
        }
        self.skipped.push(name);
        self.refused.get_or_insert(error);
        Ok(())
    }

    /// Le schéma. `apart` : ce qui n'est à aucune page.
    ///
    /// # Errors
    /// Aucune page ne se lit, ou le schéma ne tient pas dans les bornes d'un document.
    pub fn finish(mut self, mut apart: Report) -> Result<Import, ImportError> {
        if self.pages.is_empty()
            && let Some(error) = self.refused
        {
            return Err(error);
        }
        for name in self.skipped {
            apart.add(Reason::UnreadPage, || name, None, None);
        }
        let shape = main_shape(&self.links);
        for link in &mut self.links {
            link.shape = link.shape.filter(|own| *own != shape);
        }
        let mut title = String::new();
        if self.sheets.len() < 2 {
            // Une seule page ne s'écrit pas, et aucun objet n'en dit rien.
            title = self.sheets.pop().map(|sheet| sheet.name).unwrap_or_default();
            let devices = self.devices.iter_mut().map(|device| &mut device.page);
            let links = self.links.iter_mut().map(|link| &mut link.page);
            let areas = self.areas.iter_mut().map(|area| &mut area.page);
            let notes = self.notes.iter_mut().map(|note| &mut note.page);
            for page in devices.chain(links).chain(areas).chain(notes) {
                *page = None;
            }
        }
        let document = Document::paged(title, self.sheets, self.devices, self.links)
            .and_then(|document| document.with_vlans(self.vlans))
            .and_then(|document| document.with_areas(self.areas))
            .and_then(|document| document.with_notes(self.notes))
            .map_err(ImportError::Model)?;
        Ok(Import {
            document: Arc::new(document.with_cabling(Cabling { shape, combed: false })),
            pages: self.pages,
            shared: Vec::new(),
            apart,
        })
    }
}

/// La forme de câble la plus fréquente : elle devient celle du schéma.
fn main_shape(links: &[Link]) -> CableShape {
    let count = |shape| links.iter().filter(|link| link.shape == Some(shape)).count();
    let shapes = [CableShape::Curved, CableShape::Angled, CableShape::Straight];
    shapes
        .into_iter()
        .max_by_key(|shape| count(*shape))
        .unwrap_or_default()
}
