//! Ce qu'un fichier contient et que cette version ne connaît pas. Elle le garde, et le réécrit.

use crate::archive::Entry;
use crate::error::{FormatError, short};
use crate::json::{Json, Object, compact, is_sound};
use crate::words::Word;
use kyf_model::ObjectId;
use std::collections::HashMap;

/// Ce qu'une version ne connaît pas d'un fichier, rangé par identifiant à part du document : une commande n'en sait rien, un
/// objet rendu par « Annuler » le retrouve, et une copie ne le reçoit pas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub(crate) manifest: Extra,
    pub(crate) root: Extra,
    pub(crate) cabling: Extra,
    pub(crate) labels: Extra,
    /// Des pages, des VLAN, des équipements, des câbles et des agrégats : leurs identifiants sont tous différents.
    pub(crate) objects: HashMap<ObjectId, Extra>,
    /// Des interfaces, par équipement.
    pub(crate) ports: HashMap<ObjectId, HashMap<ObjectId, Extra>>,
    /// De ce qu'un équipement ou un câble a sur une autre page que la sienne : par objet, puis par page.
    pub(crate) elsewhere: HashMap<ObjectId, HashMap<ObjectId, Extra>>,
    /// Les entrées de l'archive, dans leur ordre.
    pub(crate) entries: Vec<Entry>,
    /// Vrai pour un fichier en lecture seule.
    pub(crate) is_locked: bool,
}

impl Kept {
    /// Vrai s'il n'y a rien à garder.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Vrai pour un fichier en lecture seule : [`crate::write`] refusera.
    pub fn is_locked(&self) -> bool {
        self.is_locked
    }

    /// Vrai s'il garde quelque chose de cet objet : l'ôter du document l'ôterait aussi du fichier.
    pub fn knows(&self, id: &ObjectId) -> bool {
        self.objects.contains_key(id)
    }

    /// Mémoire estimée, en octets.
    pub fn weight(&self) -> usize {
        let whole = [&self.manifest, &self.root, &self.cabling, &self.labels];
        let ports = self.ports.values().flat_map(HashMap::values);
        let elsewhere = self.elsewhere.values().flat_map(HashMap::values);
        let extras = whole.into_iter().chain(self.objects.values());
        let extras = extras.chain(ports).chain(elsewhere);
        let entries = self.entries.iter().map(Entry::weight);
        size_of::<Self>() + extras.map(Extra::weight).sum::<usize>() + entries.sum::<usize>()
    }

    /// Les noms des entrées gardées, dans leur ordre.
    pub fn entries(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|entry| &*entry.name)
    }

    pub(crate) fn port(&self, device: &ObjectId, port: &ObjectId) -> Option<&Extra> {
        self.ports.get(device)?.get(port)
    }

    pub(crate) fn on_page(&self, object: &ObjectId, page: &ObjectId) -> Option<&Extra> {
        self.elsewhere.get(object)?.get(page)
    }
}

/// Ce qui est inconnu dans un objet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extra {
    /// Les champs inconnus et leur valeur, dans l'ordre du fichier.
    fields: Vec<(String, String)>,
    /// Les champs connus dont la valeur ne l'est pas. Le document a leur valeur par défaut.
    unknown: Vec<(&'static str, String)>,
    /// Ce qui est inconnu dans les objets qu'il contient.
    nested: Vec<(&'static str, Extra)>,
}

impl Extra {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.unknown.is_empty() && self.nested.is_empty()
    }

    fn weight(&self) -> usize {
        let fields = self.fields.iter().map(|(key, value)| key.len() + value.len());
        let unknown = self.unknown.iter().map(|(_, value)| value.len());
        let nested = self.nested.iter().map(|(_, extra)| extra.weight());
        let lines = self.fields.len() + self.unknown.len();
        size_of::<Self>()
            + lines * size_of::<(String, String)>()
            + fields.chain(unknown).chain(nested).sum::<usize>()
    }

    pub fn nested(&self, key: &str) -> Option<&Self> {
        self.nested
            .iter()
            .find_map(|(own, extra)| (*own == key).then_some(extra))
    }

    pub fn nested_mut(&mut self, key: &str) -> Option<&mut Self> {
        self.nested
            .iter_mut()
            .find_map(|(own, extra)| (*own == key).then_some(extra))
    }

    /// Oublie la valeur gardée d'un champ connu.
    pub fn forget(&mut self, key: &str) {
        self.unknown.retain(|(own, _)| *own != key);
    }

    pub fn remember(&mut self, key: &'static str, value: &str) {
        self.forget(key);
        self.unknown.push((key, value.to_owned()));
    }

    /// Les champs inconnus, après ceux que nous connaissons.
    pub fn write(&self, json: &mut Json) {
        for (key, value) in &self.fields {
            json.raw(key, value);
        }
    }

    /// La valeur gardée d'un champ connu.
    pub fn unknown(&self, key: &str) -> Option<&str> {
        self.unknown
            .iter()
            .find_map(|(own, value)| (*own == key).then_some(value.as_str()))
    }
}

/// Écrit un mot. `None` pour la valeur par défaut : elle ne s'écrit pas, sauf si le fichier en avait une que nous ne connaissons
/// pas. Un mot choisi depuis la remplace, et [`Kept::forget`] l'oublie.
pub fn write_word(json: &mut Json, key: &'static str, word: Option<impl Word>, extra: Option<&Extra>) {
    match (word, extra.and_then(|extra| extra.unknown(key))) {
        (Some(word), _) => json.text_field(key, word.text()),
        (None, Some(value)) => json.raw(key, value),
        (None, None) => {}
    }
}

/// Un objet en cours de lecture, et ce qu'on y trouve d'inconnu.
pub struct Opened<'a> {
    pub object: Object<'a>,
    unknown: Vec<(&'static str, String)>,
    nested: Vec<(&'static str, Extra)>,
}

impl<'a> Opened<'a> {
    pub fn new(object: Object<'a>) -> Self {
        Self {
            object,
            unknown: Vec::new(),
            nested: Vec::new(),
        }
    }

    pub fn word<W: Word>(&mut self, key: &'static str) -> Result<Option<W>, FormatError> {
        self.object.word(key, &mut self.unknown)
    }

    /// Garde telle quelle la valeur d'un champ connu.
    pub fn keep(&mut self, key: &'static str, value: &str) {
        self.unknown.push((key, value.to_owned()));
    }

    pub fn nest(&mut self, key: &'static str, extra: Extra) {
        if !extra.is_empty() {
            self.nested.push((key, extra));
        }
    }

    /// Ce qui reste d'inconnu, une fois les champs connus pris.
    pub fn finish(self, room: &mut Room) -> Result<Extra, FormatError> {
        let mut extra = Extra {
            nested: self.nested,
            ..Extra::default()
        };
        for (key, raw) in self.object.rest() {
            let value = raw.get();
            if !room.take(key, value) {
                return Ok(extra);
            }
            if !is_sound(value) {
                return Err(self.object.invalid(&short(key)));
            }
            extra.fields.push((key.to_owned(), compact(value)));
        }
        for (key, value) in self.unknown {
            if room.take(key, &value) {
                extra.unknown.push((key, compact(&value)));
            }
        }
        Ok(extra)
    }
}

/// La place qui reste pour l'inconnu.
pub struct Room {
    left: usize,
    /// Vrai si tout n'a pas tenu : le fichier ne peut plus se réécrire.
    pub is_full: bool,
}

impl Room {
    pub fn new(most: usize) -> Self {
        Self {
            left: most,
            is_full: false,
        }
    }

    /// Compte ce qui entoure l'inconnu d'une autre page : il peut s'écrire seul, sans rien que le document compte.
    pub fn take_page(&mut self, page: &ObjectId) {
        let mut id = Json::default();
        id.text(page.as_str());
        self.take("elsewhere", "[{},]");
        self.take("page", &id.0);
    }

    /// Compte un champ, tel qu'il s'écrira. Faux s'il ne tient pas.
    fn take(&mut self, key: &str, value: &str) -> bool {
        let mut json = Json::default();
        json.key(key);
        let size = json.0.len() + value.len();
        self.is_full |= size > self.left;
        if !self.is_full {
            self.left -= size;
        }
        !self.is_full
    }
}
