//! Écrire ce que l'on note d'équipements : leur statut, leur importance, leur inventaire.

use crate::{Detail, DeviceText, Refusal, Transaction};
use kyf_model::{
    Change, Device, DeviceDetails, Document, MAX_DETAIL, MAX_LONG_DETAIL, ObjectId, Patch, noted, one_line,
};
use std::collections::HashSet;

impl DeviceText {
    /// Caractères de ce texte, au plus.
    pub const fn most(self) -> usize {
        match self {
            Self::Description | Self::Notes => MAX_LONG_DETAIL,
            _ => MAX_DETAIL,
        }
    }

    /// Vrai s'il a plusieurs lignes.
    pub const fn is_long(self) -> bool {
        matches!(self, Self::Description | Self::Notes)
    }

    /// Ce qui en est gardé : sans signe caché, sur une ligne s'il est court.
    pub fn clean(self, text: &str) -> String {
        if self.is_long() {
            lines(text)
        } else {
            one_line(text)
        }
    }

    /// Ce texte, dans ce que l'on note.
    pub fn of(self, details: &DeviceDetails) -> &str {
        match self {
            Self::Description => &details.description,
            Self::Vendor => &details.vendor,
            Self::Model => &details.model,
            Self::Serial => &details.serial,
            Self::AssetTag => &details.asset_tag,
            Self::Site => &details.site,
            Self::Room => &details.room,
            Self::Rack => &details.rack,
            Self::RackUnit => &details.rack_unit,
            Self::Warranty => &details.warranty,
            Self::Gateway => &details.gateway,
            Self::Dns => &details.dns,
            Self::Notes => &details.notes,
        }
    }

    fn of_mut(self, details: &mut DeviceDetails) -> &mut String {
        match self {
            Self::Description => &mut details.description,
            Self::Vendor => &mut details.vendor,
            Self::Model => &mut details.model,
            Self::Serial => &mut details.serial,
            Self::AssetTag => &mut details.asset_tag,
            Self::Site => &mut details.site,
            Self::Room => &mut details.room,
            Self::Rack => &mut details.rack,
            Self::RackUnit => &mut details.rack_unit,
            Self::Warranty => &mut details.warranty,
            Self::Gateway => &mut details.gateway,
            Self::Dns => &mut details.dns,
            Self::Notes => &mut details.notes,
        }
    }
}

/// Un texte de plusieurs lignes : chacune nettoyée, avec son retrait. Ni ligne blanche au début, ni à la fin.
fn lines(text: &str) -> String {
    let text = text
        .replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let each = text.split('\n').map(|line| {
        let own = one_line(line);
        let indent = line.len() - line.trim_start_matches(' ').len();
        if own.is_empty() {
            own
        } else {
            format!("{}{own}", " ".repeat(indent))
        }
    });
    let all: Vec<String> = each.collect();
    let all = all.join("\n");
    all.trim_matches('\n').to_owned()
}

/// Un équipement verrouillé s'écrit aussi : le verrou ne tient que sa place.
pub fn plan(
    document: &Document,
    chosen: &HashSet<&ObjectId>,
    detail: &Detail,
) -> Result<Transaction, Refusal> {
    let text = match detail {
        Detail::Text(which, text) => {
            let text = which.clean(text);
            if text.chars().nth(which.most()).is_some() {
                return Err(Refusal::DetailTooLong { most: which.most() });
            }
            text
        }
        _ => String::new(),
    };
    let devices = document.devices().iter().enumerate();
    let devices = devices.filter(|(_, device)| chosen.contains(&device.id));
    let changes = devices.filter_map(|(rank, device)| {
        let mut own = device.details.as_deref().cloned().unwrap_or_default();
        match detail {
            Detail::Status(status) => own.status = *status,
            Detail::Criticality(criticality) => own.criticality = *criticality,
            // Le même à l'œil : ce qu'un autre logiciel a écrit reste tel quel.
            Detail::Text(which, _) if which.clean(which.of(&own)) == text => {}
            Detail::Text(which, _) => which.of_mut(&mut own).clone_from(&text),
        }
        if device.details.as_deref() == Some(&own)
            || device.details.is_none() && own == DeviceDetails::default()
        {
            return None;
        }
        let after = Device {
            details: noted(own),
            ..device.clone()
        };
        Some(Change::replaced(rank, device.clone(), after))
    });
    Ok(Transaction {
        patch: Patch {
            devices: changes.collect(),
            ..Patch::default()
        },
        ..Transaction::default()
    })
}
