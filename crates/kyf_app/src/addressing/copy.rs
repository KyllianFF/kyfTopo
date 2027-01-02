//! L'adressage pour un tableur : le tableau des plages à coller, et une ligne par adresse prise à exporter.

use super::{Addressing, Range, texts};
use crate::exporting::guarded;
use crate::legend::declared;
use kyf_model::{Document, one_line};
use std::collections::HashSet;

/// Les titres de ce que l'on colle.
const COLUMNS: [&str; 8] = [
    "VLAN",
    "Nom",
    "Plage",
    "Passerelle",
    "Prises",
    "Libres",
    "Prochaine libre",
    "À vérifier",
];

/// Une ligne de l'export : VLAN, nom, plage, passerelle, adresse, équipement, port, pages.
pub(crate) type Row = [String; 8];

impl Addressing {
    /// Le tableau des plages, à coller dans un tableur : des colonnes séparées par des tabulations. Ce qui serait une formule est précédé
    /// d'une apostrophe, comme à l'export.
    pub fn table(&self) -> String {
        let mut out = COLUMNS.join("\t");
        for range in &self.ranges {
            let (number, name) = vlan(range);
            let cells = [
                number,
                name,
                range.subnet.to_string(),
                gateways(range),
                range.content.taken.len().to_string(),
                range.content.free.to_string(),
                range
                    .content
                    .next()
                    .map_or_else(String::new, |own| own.to_string()),
                texts::warnings(self, range).join(", "),
            ];
            out.push_str("\r\n");
            out.push_str(&cells.map(|text| guarded(&one_line(&text))).join("\t"));
        }
        out
    }

    /// Les rangs des équipements que ces lignes nomment.
    pub(crate) fn devices(&self) -> impl Iterator<Item = usize> {
        let taken = self.ranges.iter().flat_map(|range| &range.content.taken);
        taken.flat_map(|one| &one.holders).map(|own| own.device)
    }

    /// Une ligne par adresse prise, et par équipement qui l'a : un doublon en fait deux. Une plage vide, ou qu'un autre VLAN a déjà, garde une
    /// ligne sans adresse. `shown` : le même document, où les noms se lisent
    /// s'ils sont masqués.
    pub(crate) fn rows(&self, shown: &Document) -> Vec<Row> {
        let vlans = declared(shown);
        let mut rows = Vec::new();
        let mut done = HashSet::new();
        for range in &self.ranges {
            let number = range.vlan.as_ref().map(|vlan| vlan.number);
            let name = number.and_then(|number| vlans.get(&number));
            let name = name.map_or_else(String::new, |vlan| vlan.name.trim().to_owned());
            let number = number.map_or_else(String::new, |number| number.to_string());
            let gateways = gateways(range);
            // Une plage que deux VLAN déclarent a les mêmes adresses : elles ne sortent qu'une fois.
            let is_twin = !done.insert(range.subnet);
            if is_twin || range.content.taken.is_empty() {
                let [address, device, port, pages] = Default::default();
                let subnet = range.subnet.to_string();
                rows.push([number, name, subnet, gateways, address, device, port, pages]);
                continue;
            }
            for one in &range.content.taken {
                let holders = one.holders.iter().filter_map(|own| {
                    let device = shown.devices().get(own.device)?;
                    let port = own.port.and_then(|port| device.interfaces.get(port));
                    let port = port.map_or_else(String::new, |port| port.name.trim().to_owned());
                    Some([device.name.trim().to_owned(), port, texts::pages(shown, device)])
                });
                let nobody = one.holders.is_empty().then(Default::default);
                for [device, port, pages] in holders.chain(nobody) {
                    rows.push([
                        number.clone(),
                        name.clone(),
                        range.subnet.to_string(),
                        gateways.clone(),
                        one.address.to_string(),
                        device,
                        port,
                        pages,
                    ]);
                }
            }
        }
        rows
    }
}

/// Le numéro et le nom du VLAN, vides s'il n'y en a pas.
fn vlan(range: &Range) -> (String, String) {
    let own = range.vlan.as_ref();
    (
        own.map_or_else(String::new, |vlan| vlan.number.to_string()),
        own.and_then(|vlan| vlan.name.clone()).unwrap_or_default(),
    )
}

fn gateways(range: &Range) -> String {
    let all: Vec<String> = range
        .content
        .gateways()
        .map(|own| own.address.to_string())
        .collect();
    all.join(", ")
}
