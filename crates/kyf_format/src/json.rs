//! Lire un objet JSON champ par champ, et en écrire un.
//!
//! Chaque valeur reste d'abord le texte du fichier. Un champ connu se lit de ce texte ; un champ inconnu le garde tel quel.

use crate::error::{FormatError, short};
use crate::words::Word;
use serde::de::{Deserialize, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::{self, Write};
use std::marker::PhantomData;

/// Champs d'un objet, au plus. Nous n'en écrivons pas vingt.
const MAX_FIELDS: usize = 10_000;

/// Une liste dont seuls les `MAX` premiers éléments sont gardés. `total` compte aussi les autres.
pub struct List<T, const MAX: usize> {
    pub items: Vec<T>,
    pub total: usize,
}

impl<'de, T: Deserialize<'de>, const MAX: usize> Deserialize<'de> for List<T, MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader<T, const MAX: usize>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for Reader<T, MAX> {
            type Value = List<T, MAX>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("une liste")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::new();
                while items.len() < MAX {
                    match sequence.next_element()? {
                        Some(item) => items.push(item),
                        None => break,
                    }
                }
                let mut total = items.len();
                while sequence.next_element::<IgnoredAny>()?.is_some() {
                    total += 1;
                }
                Ok(List { items, total })
            }
        }
        deserializer.deserialize_seq(Reader(PhantomData))
    }
}

/// Le nom d'un champ, pris dans le fichier quand il s'y trouve tel quel.
struct Key<'a>(Cow<'a, str>);

impl<'de> Deserialize<'de> for Key<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Key<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("un nom de champ")
            }

            fn visit_borrowed_str<E>(self, text: &'de str) -> Result<Self::Value, E> {
                Ok(Key(Cow::Borrowed(text)))
            }

            fn visit_str<E>(self, text: &str) -> Result<Self::Value, E> {
                Ok(Key(Cow::Owned(text.to_owned())))
            }
        }
        deserializer.deserialize_str(Reader)
    }
}

/// Les champs d'un objet, dans l'ordre du fichier.
struct Fields<'a>(Vec<(Cow<'a, str>, &'a RawValue)>);

impl<'de> Deserialize<'de> for Fields<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Fields<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("un objet")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut fields = Vec::new();
                while let Some(Key(key)) = map.next_key()? {
                    if fields.len() == MAX_FIELDS {
                        return Err(serde::de::Error::custom("trop de champs"));
                    }
                    fields.push((key, map.next_value()?));
                }
                Ok(Fields(fields))
            }
        }
        deserializer.deserialize_map(Reader)
    }
}

/// Un objet du fichier. Ses champs se prennent un par un ; ceux qui restent sont inconnus.
pub struct Object<'a> {
    fields: Vec<(Cow<'a, str>, Option<&'a RawValue>)>,
    /// Où il est, pour le nommer s'il n'a pas d'identifiant : `devices[3]`.
    place: Place<'a>,
    id: Option<String>,
}

/// La place d'un objet dans le fichier.
#[derive(Clone, Copy)]
pub enum Place<'a> {
    /// Une entrée de l'archive.
    Entry(&'static str),
    /// Un élément d'une liste, avec son rang.
    Item(&'static str, usize),
    /// Un champ d'un objet, avec l'identifiant de celui-ci.
    Within(&'a str, &'static str),
}

impl fmt::Display for Place<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entry(name) => f.write_str(name),
            Self::Item(list, rank) => write!(f, "{list}[{rank}]"),
            Self::Within(owner, field) => write!(f, "{}.{field}", short(owner)),
        }
    }
}

impl<'a> Object<'a> {
    /// Lit une entrée entière.
    pub fn entry(name: &'static str, text: &'a str) -> Result<Self, FormatError> {
        let fields = serde_json::from_str(text).map_err(|error| FormatError::Json {
            entry: name,
            line: error.line(),
            column: error.column(),
        })?;
        Self::new(fields, Place::Entry(name))
    }

    /// Lit un objet qui en est à cette place.
    pub fn nested(raw: &'a RawValue, place: Place<'a>) -> Result<Self, FormatError> {
        let fields = serde_json::from_str(raw.get());
        let fields = fields.map_err(|_| match place {
            Place::Within(owner, field) => FormatError::InvalidField {
                object: short(owner),
                field: field.to_owned(),
            },
            place => FormatError::InvalidField {
                object: place.to_string(),
                field: "{}".to_owned(),
            },
        })?;
        Self::new(fields, place)
    }

    fn new(Fields(fields): Fields<'a>, place: Place<'a>) -> Result<Self, FormatError> {
        let double = if fields.len() <= 16 {
            let is_double = |rank: usize| fields[..rank].iter().any(|(key, _)| *key == fields[rank].0);
            (1..fields.len()).find(|rank| is_double(*rank))
        } else {
            let mut seen = HashSet::with_capacity(fields.len());
            fields.iter().position(|(key, _)| !seen.insert(key))
        };
        let double = double
            .and_then(|rank| fields.get(rank))
            .map(|(key, _)| short(key));
        let fields = fields.into_iter().map(|(key, raw)| (key, Some(raw)));
        let object = Self {
            fields: fields.collect(),
            place,
            id: None,
        };
        match double {
            Some(field) => Err(FormatError::DuplicateKey {
                object: object.label(),
                field,
            }),
            None => Ok(object),
        }
    }

    /// Son identifiant, après celui de l'équipement pour une interface ; sinon sa place.
    fn label(&self) -> String {
        match (&self.id, self.place) {
            (Some(id), Place::Within(owner, _)) => format!("{} / {}", short(owner), short(id)),
            (Some(id), _) => short(id),
            (None, place) => place.to_string(),
        }
    }

    /// Donne son identifiant, pour le nommer dans un refus.
    pub fn name(&mut self, id: &str) {
        self.id = Some(id.to_owned());
    }

    pub fn invalid(&self, field: &str) -> FormatError {
        FormatError::InvalidField {
            object: self.label(),
            field: field.to_owned(),
        }
    }

    /// Le texte d'un champ. Il ne compte plus parmi les inconnus.
    pub fn raw(&mut self, key: &'static str) -> Option<&'a RawValue> {
        let field = self.fields.iter_mut().find(|(own, _)| own == key);
        field.and_then(|(_, raw)| raw.take())
    }

    /// Un champ facultatif.
    pub fn read<T: Deserialize<'a>>(&mut self, key: &'static str) -> Result<Option<T>, FormatError> {
        let Some(raw) = self.raw(key) else { return Ok(None) };
        let value = serde_json::from_str(raw.get());
        value.map(Some).map_err(|_| self.invalid(key))
    }

    /// Un champ nécessaire.
    pub fn need<T: Deserialize<'a>>(&mut self, key: &'static str) -> Result<T, FormatError> {
        self.read(key)?.ok_or_else(|| self.invalid(key))
    }

    /// Un mot d'une liste fermée. Un mot inconnu rejoint `unknown`, et compte comme absent.
    pub fn word<W: Word>(
        &mut self,
        key: &'static str,
        unknown: &mut Vec<(&'static str, String)>,
    ) -> Result<Option<W>, FormatError> {
        let Some(raw) = self.raw(key) else { return Ok(None) };
        let text: String = serde_json::from_str(raw.get()).map_err(|_| self.invalid(key))?;
        let word = W::find(&text);
        if word.is_none() {
            unknown.push((key, raw.get().to_owned()));
        }
        Ok(word)
    }

    /// Une liste, de `MAX` éléments au plus. Absente, elle est vide.
    pub fn list<T: Deserialize<'a>, const MAX: usize>(
        &mut self,
        key: &'static str,
    ) -> Result<Vec<T>, FormatError> {
        let list: Option<List<T, MAX>> = self.read(key)?;
        let list = list.unwrap_or(List {
            items: Vec::new(),
            total: 0,
        });
        if list.total > MAX {
            return Err(FormatError::TooMany {
                object: self.label(),
                field: key,
                most: MAX,
            });
        }
        Ok(list.items)
    }

    /// Les champs que rien n'a pris.
    pub fn rest(&self) -> impl Iterator<Item = (&str, &'a RawValue)> {
        self.fields
            .iter()
            .filter_map(|(key, raw)| Some((&**key, (*raw)?)))
    }
}

/// Une valeur inconnue sans espace entre ses morceaux, pour qu'un objet reste sur sa ligne.
pub fn compact(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let (mut in_text, mut is_escaped) = (false, false);
    for c in raw.chars() {
        if in_text {
            in_text = is_escaped || c != '"';
            is_escaped = !is_escaped && c == '\\';
        } else if [' ', '\t', '\n', '\r'].contains(&c) {
            continue;
        } else {
            in_text = c == '"';
        }
        text.push(c);
    }
    text
}

/// Vrai si une valeur inconnue se lira aussi demain : profondeur bornée, aucune clé en double.
pub fn is_sound(raw: &str) -> bool {
    struct Checked;
    impl<'de> DeserializeSeed<'de> for Checked {
        type Value = ();

        fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
            deserializer.deserialize_any(self)
        }
    }
    impl<'de> Visitor<'de> for Checked {
        type Value = ();

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("une valeur")
        }

        fn visit_bool<E>(self, _: bool) -> Result<(), E> {
            Ok(())
        }

        fn visit_i64<E>(self, _: i64) -> Result<(), E> {
            Ok(())
        }

        fn visit_u64<E>(self, _: u64) -> Result<(), E> {
            Ok(())
        }

        fn visit_f64<E>(self, _: f64) -> Result<(), E> {
            Ok(())
        }

        fn visit_str<E>(self, _: &str) -> Result<(), E> {
            Ok(())
        }

        fn visit_unit<E>(self) -> Result<(), E> {
            Ok(())
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<(), A::Error> {
            while sequence.next_element_seed(Self)?.is_some() {}
            Ok(())
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
            let mut seen = HashSet::new();
            while let Some(Key(key)) = map.next_key()? {
                if !seen.insert(key) {
                    return Err(serde::de::Error::custom("clé en double"));
                }
                map.next_value_seed(Self)?;
            }
            Ok(())
        }
    }
    let mut deserializer = serde_json::Deserializer::from_str(raw);
    Checked.deserialize(&mut deserializer).is_ok()
}

/// Un texte JSON qui s'écrit. Écrire dans un texte n'échoue jamais.
#[derive(Default)]
pub struct Json(pub String);

impl Json {
    /// Un texte entre guillemets.
    pub fn text(&mut self, text: &str) {
        self.0.push('"');
        let mut from = 0;
        for (at, byte) in text.bytes().enumerate() {
            if byte >= b' ' && byte != b'"' && byte != b'\\' {
                continue;
            }
            self.0.push_str(text.get(from..at).unwrap_or_default());
            from = at + 1;
            if byte < b' ' {
                let _ = write!(self.0, "\\u{byte:04x}");
            } else {
                self.0.push('\\');
                self.0.push(char::from(byte));
            }
        }
        self.0.push_str(text.get(from..).unwrap_or_default());
        self.0.push('"');
    }

    /// Un nombre, dans son écriture la plus courte : 24 caractères au plus.
    pub fn number(&mut self, value: f64) {
        let is_whole =
            value.fract() == 0.0 && value.abs() < 1e15 && !(value == 0.0 && value.is_sign_negative());
        let _ = if is_whole {
            write!(self.0, "{value:.0}")
        } else {
            write!(self.0, "{value:?}")
        };
    }

    /// Le nom d'un champ, après une virgule si besoin.
    pub fn key(&mut self, key: &str) {
        if !self.0.ends_with(['{', '\n']) {
            self.0.push(',');
        }
        self.text(key);
        self.0.push(':');
    }

    /// Un champ dont la valeur est déjà du JSON.
    pub fn raw(&mut self, key: &str, value: &str) {
        self.key(key);
        self.0.push_str(value);
    }

    pub fn text_field(&mut self, key: &str, value: &str) {
        self.key(key);
        self.text(value);
    }

    pub fn number_field(&mut self, key: &str, value: f64) {
        self.key(key);
        self.number(value);
    }

    /// `value`, s'il n'est pas celui par défaut.
    pub fn flag(&mut self, key: &str, value: bool, default: bool) {
        if value != default {
            self.raw(key, if value { "true" } else { "false" });
        }
    }

    /// Un objet qui ne s'écrit que s'il a quelque chose à dire.
    pub fn object(&mut self, key: &str, write: impl FnOnce(&mut Self)) {
        let start = self.0.len();
        self.key(key);
        self.0.push('{');
        let empty = self.0.len();
        write(self);
        if self.0.len() == empty {
            self.0.truncate(start);
        } else {
            self.0.push('}');
        }
    }

    /// Une liste dont les éléments se décident en l'écrivant : `write` ajoute chacun avec [`Json::item`]. Vide, elle ne s'écrit pas.
    pub fn list(&mut self, key: &str, write: impl FnOnce(&mut Self)) {
        let start = self.0.len();
        self.key(key);
        self.0.push('[');
        let empty = self.0.len();
        write(self);
        if self.0.len() == empty {
            self.0.truncate(start);
        } else {
            self.0.push(']');
        }
    }

    /// Un objet d'une [`Json::list`].
    pub fn item(&mut self, write: impl FnOnce(&mut Self)) {
        if !self.0.ends_with('[') {
            self.0.push(',');
        }
        self.0.push('{');
        write(self);
        self.0.push('}');
    }

    /// Des valeurs séparées par des virgules, entre crochets.
    pub fn row<T>(&mut self, items: impl IntoIterator<Item = T>, mut write: impl FnMut(&mut Self, T)) {
        self.0.push('[');
        for (rank, item) in items.into_iter().enumerate() {
            if rank > 0 {
                self.0.push(',');
            }
            write(self, item);
        }
        self.0.push(']');
    }

    /// Une liste d'objets, un par ligne. Vide, elle ne s'écrit pas.
    pub fn lines<T>(&mut self, key: &str, items: &[T], mut write: impl FnMut(&mut Self, &T)) {
        if items.is_empty() {
            return;
        }
        self.key(key);
        self.row(items, |json, item| {
            json.0.push('\n');
            write(json, item);
        });
        self.0.pop();
        self.0.push_str("\n]");
    }
}
