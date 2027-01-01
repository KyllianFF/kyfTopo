//! Un petit lecteur de PDF, pour les essais : il suit la table des objets, ouvre les flux et rend le texte comme un programme qui copie.
//! Il refuse ce qu'un lecteur strict refuserait, et ne connaît que ce que le programme écrit.

use flate2::read::ZlibDecoder;
use std::collections::BTreeMap;
use std::io::Read as _;

/// Ce qu'un PDF sait dire.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Number(f64),
    Name(String),
    Text(Vec<u8>),
    Word(String),
    List(Vec<Value>),
    Table(BTreeMap<String, Value>),
    Link(usize),
}

impl Value {
    pub fn get(&self, key: &str) -> &Self {
        match self {
            Self::Table(own) => own.get(key).unwrap_or(&Self::Null),
            _ => &Self::Null,
        }
    }

    pub fn number(&self) -> f64 {
        match self {
            Self::Number(own) => *own,
            other => panic!("un nombre, pas {other:?}"),
        }
    }

    pub fn list(&self) -> &[Self] {
        match self {
            Self::List(own) => own,
            Self::Null => &[],
            other => panic!("une liste, pas {other:?}"),
        }
    }

    pub fn table(&self) -> Vec<(&String, &Self)> {
        match self {
            Self::Table(own) => own.iter().collect(),
            Self::Null => Vec::new(),
            other => panic!("une table, pas {other:?}"),
        }
    }

    fn link(&self) -> usize {
        match self {
            Self::Link(own) => *own,
            other => panic!("un renvoi, pas {other:?}"),
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

const ENDS: &[u8] = b"()<>[]/% \t\r\n\x0c\0";

impl Parser<'_> {
    fn skip(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, word: &[u8]) -> bool {
        let is_here = self.bytes[self.at..].starts_with(word);
        if is_here {
            self.at += word.len();
        }
        is_here
    }

    fn word(&mut self) -> String {
        let from = self.at;
        while self.bytes.get(self.at).is_some_and(|byte| !ENDS.contains(byte)) {
            self.at += 1;
        }
        assert!(self.at > from, "un mot vide à {from}");
        String::from_utf8(self.bytes[from..self.at].to_vec()).unwrap()
    }

    fn value(&mut self) -> Option<Value> {
        self.skip();
        let first = *self.bytes.get(self.at)?;
        if self.eat(b"<<") {
            let mut own = BTreeMap::new();
            loop {
                self.skip();
                if self.eat(b">>") {
                    return Some(Value::Table(own));
                }
                assert!(self.eat(b"/"), "une clé à {}", self.at);
                let key = self.word();
                let value = self.value().unwrap();
                assert!(own.insert(key.clone(), value).is_none(), "« {key} » deux fois");
            }
        }
        if self.eat(b"<") {
            let end = self.at
                + self.bytes[self.at..]
                    .iter()
                    .position(|byte| *byte == b'>')
                    .unwrap();
            let digits = std::str::from_utf8(&self.bytes[self.at..end]).unwrap();
            self.at = end + 1;
            assert!(digits.len().is_multiple_of(2), "un chiffre de trop");
            let bytes = (0..digits.len()).step_by(2);
            return Some(Value::Text(
                bytes
                    .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
                    .collect(),
            ));
        }
        if self.eat(b"(") {
            let end = self.at
                + self.bytes[self.at..]
                    .iter()
                    .position(|byte| *byte == b')')
                    .unwrap();
            let own = self.bytes[self.at..end].to_vec();
            self.at = end + 1;
            return Some(Value::Text(own));
        }
        if self.eat(b"[") {
            let mut own = Vec::new();
            loop {
                self.skip();
                if self.eat(b"]") {
                    return Some(Value::List(own));
                }
                own.push(self.value().unwrap());
            }
        }
        if self.eat(b"/") {
            return Some(Value::Name(self.word()));
        }
        if !(first.is_ascii_digit() || first == b'-' || first == b'.') {
            return Some(Value::Word(self.word()));
        }
        let word = self.word();
        assert!(!word.contains(['e', 'E']), "un exposant : {word}");
        let number: f64 = word.parse().unwrap();
        let back = self.at;
        // « 12 0 R » : un renvoi.
        if self.eat(b" 0 R") && self.bytes.get(self.at).is_none_or(|byte| ENDS.contains(byte)) {
            return Some(Value::Link(word.parse().unwrap()));
        }
        self.at = back;
        Some(Value::Number(number))
    }
}

/// Un PDF ouvert.
pub struct Reader {
    /// Chaque objet et son flux, ouvert. L'objet `n` est au rang `n - 1`.
    pub objects: Vec<(Value, Vec<u8>)>,
    pub trailer: Value,
}

/// Un signe posé sur une page : son texte, et où il commence, en points à partir du haut.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub text: String,
    pub at: (f64, f64),
    pub size: f64,
}

/// Un texte de la page, tel qu'on le copie.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub signs: Vec<Sign>,
}

fn find(bytes: &[u8], word: &[u8]) -> Option<usize> {
    bytes.windows(word.len()).position(|own| own == word)
}

type Matrix = [f64; 6];

fn times(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|own| u16::from_be_bytes([own[0], own[1]]))
        .collect();
    String::from_utf16(&units).unwrap()
}

impl Reader {
    pub fn open(bytes: &[u8]) -> Self {
        assert!(bytes.starts_with(b"%PDF-1.7\n"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let tail = bytes.len() - 40;
        let start = tail + find(&bytes[tail..], b"startxref\n").unwrap() + 10;
        let end = start + bytes[start..].iter().position(|byte| *byte == b'\n').unwrap();
        let table: usize = std::str::from_utf8(&bytes[start..end]).unwrap().parse().unwrap();
        let mut parser = Parser { bytes, at: table };
        assert!(parser.eat(b"xref\n0 "));
        let count: usize = parser.word().parse().unwrap();
        assert!(parser.eat(b"\n0000000000 65535 f \n"));
        let mut objects = Vec::new();
        let mut last = 0;
        for number in 1..count {
            let row = &bytes[parser.at..parser.at + 20];
            assert_eq!(&row[10..], b" 00000 n \n");
            let at: usize = std::str::from_utf8(&row[..10]).unwrap().parse().unwrap();
            assert!(at > last, "les objets se suivent");
            last = at;
            objects.push(Self::object(bytes, at, number));
            parser.at += 20;
        }
        assert!(parser.eat(b"trailer\n"));
        let trailer = parser.value().unwrap();
        assert_eq!(trailer.get("Size").number() as usize, count);
        let own = Self { objects, trailer };
        own.links(&own.trailer);
        own.objects.iter().for_each(|(value, _)| own.links(value));
        own
    }

    fn object(bytes: &[u8], at: usize, number: usize) -> (Value, Vec<u8>) {
        let mut parser = Parser { bytes, at };
        assert!(
            parser.eat(format!("{number} 0 obj\n").as_bytes()),
            "l'objet {number} n'est pas là"
        );
        let value = parser.value().unwrap();
        let mut open = Vec::new();
        if parser.eat(b"stream\n") {
            let length = value.get("Length").number() as usize;
            let packed = &bytes[parser.at..parser.at + length];
            let mut decoder = ZlibDecoder::new(packed);
            decoder.read_to_end(&mut open).unwrap();
            assert_eq!(decoder.total_in() as usize, length, "des octets après la fin");
            parser.at += length;
            assert!(
                parser.eat(b"\nendstream"),
                "la longueur de l'objet {number} est fausse"
            );
        }
        assert!(parser.eat(b"\nendobj\n"), "l'objet {number} ne finit pas");
        (value, open)
    }

    /// Chaque renvoi mène à un objet qui existe.
    fn links(&self, value: &Value) {
        match value {
            Value::Link(number) => assert!((1..=self.objects.len()).contains(number)),
            Value::List(own) => own.iter().for_each(|own| self.links(own)),
            Value::Table(own) => own.values().for_each(|own| self.links(own)),
            _ => {}
        }
    }

    pub fn at<'a>(&'a self, value: &'a Value) -> &'a Value {
        match value {
            Value::Link(number) => &self.objects[number - 1].0,
            other => other,
        }
    }

    pub fn stream(&self, value: &Value) -> &[u8] {
        &self.objects[value.link() - 1].1
    }

    pub fn pages(&self) -> Vec<&Value> {
        let root = self.at(self.trailer.get("Root"));
        assert_eq!(root.get("Type"), &Value::Name("Catalog".into()));
        let tree = self.at(root.get("Pages"));
        let pages: Vec<&Value> = tree.get("Kids").list().iter().map(|page| self.at(page)).collect();
        assert_eq!(tree.get("Count").number() as usize, pages.len());
        for page in &pages {
            assert_eq!(page.get("Type"), &Value::Name("Page".into()));
            assert_eq!(page.get("Parent"), root.get("Pages"));
        }
        pages
    }

    /// Ce que le fichier dit de lui-même, clé par clé.
    pub fn about(&self) -> BTreeMap<String, String> {
        let own = self.at(self.trailer.get("Info")).table();
        own.into_iter()
            .map(|(key, value)| {
                let Value::Text(bytes) = value else { panic!() };
                assert_eq!(bytes[..2], [0xfe, 0xff]);
                (key.clone(), utf16(&bytes[2..]))
            })
            .collect()
    }

    /// Ce qu'écrit chaque signe d'une police, et sa largeur.
    fn font(&self, font: &Value) -> (BTreeMap<u16, String>, Vec<f64>) {
        let font = self.at(font);
        let mut parser = Parser {
            bytes: self.stream(font.get("ToUnicode")),
            at: 0,
        };
        let (mut map, mut inside) = (BTreeMap::new(), None);
        while let Some(value) = parser.value() {
            match value {
                Value::Number(count) => inside = Some(count as usize),
                Value::Word(word) if word == "beginbfchar" => {
                    let count = inside.unwrap();
                    assert!((1..=100).contains(&count));
                    for _ in 0..count {
                        let (Some(Value::Text(from)), Some(Value::Text(to))) =
                            (parser.value(), parser.value())
                        else {
                            panic!("une ligne de la table")
                        };
                        let sign = u16::from_be_bytes([from[0], from[1]]);
                        assert!(map.insert(sign, utf16(&to)).is_none());
                    }
                    assert_eq!(parser.value(), Some(Value::Word("endbfchar".into())));
                }
                _ => {}
            }
        }
        let inner = self.at(&font.get("DescendantFonts").list()[0]);
        let widths = inner.get("W").list()[1].list();
        (map, widths.iter().map(Value::number).collect())
    }

    /// Tous les textes d'une page, dans l'ordre où ils sont écrits.
    pub fn texts(&self, page: &Value) -> Vec<Said> {
        let top = page.get("MediaBox").list()[3].number();
        let mut out = Vec::new();
        let start = [1.0, 0.0, 0.0, -1.0, 0.0, top];
        self.walk(
            self.stream(page.get("Contents")),
            self.at(page.get("Resources")),
            start,
            &mut out,
        );
        out
    }

    fn walk(&self, bytes: &[u8], resources: &Value, start: Matrix, out: &mut Vec<Said>) {
        let mut parser = Parser { bytes, at: 0 };
        // « start » compte déjà vers le bas.
        let (mut stack, mut own) = (Vec::new(), start);
        let mut pile: Vec<Value> = Vec::new();
        let mut told = None;
        let (mut text, mut font, mut size, mut signs) = ([0.0; 6], None, 0.0, Vec::new());
        let mut is_text = false;
        while let Some(value) = parser.value() {
            let Value::Word(word) = value else {
                pile.push(value);
                continue;
            };
            let numbers = |pile: &[Value]| -> Matrix {
                let all: Vec<f64> = pile.iter().map(Value::number).collect();
                all.try_into().unwrap()
            };
            match &*word {
                "q" => stack.push(own),
                "Q" => own = stack.pop().expect("un « Q » de trop"),
                "cm" => own = times(numbers(&pile), own),
                "BDC" => {
                    let Value::Text(bytes) = pile[1].get("ActualText") else {
                        panic!()
                    };
                    told = Some(utf16(&bytes[2..]));
                }
                "BT" => {
                    assert!(!is_text);
                    (is_text, signs) = (true, Vec::new());
                }
                "Tm" => text = numbers(&pile),
                "Tf" => {
                    let Value::Name(name) = &pile[0] else { panic!() };
                    font = Some(self.font(resources.get("Font").get(name)));
                    size = pile[1].number();
                }
                "TJ" => {
                    assert!(is_text);
                    let (map, widths) = font.as_ref().unwrap();
                    for part in pile[0].list() {
                        let mut along = 0.0;
                        match part {
                            Value::Number(step) => along = -step / 1_000.0 * size,
                            Value::Text(bytes) => {
                                for sign in bytes.chunks(2) {
                                    let sign = u16::from_be_bytes([sign[0], sign[1]]);
                                    let here = times(times([1.0, 0.0, 0.0, 1.0, along, 0.0], text), own);
                                    signs.push(Sign {
                                        text: map.get(&sign).cloned().unwrap_or_default(),
                                        at: (here[4], here[5]),
                                        size: size * here[2].hypot(here[3]),
                                    });
                                    along += widths[usize::from(sign)] / 1_000.0 * size;
                                }
                            }
                            other => panic!("{other:?}"),
                        }
                        text = times([1.0, 0.0, 0.0, 1.0, along, 0.0], text);
                    }
                }
                "ET" => {
                    is_text = false;
                    let read: String = signs.iter().map(|sign: &Sign| &*sign.text).collect();
                    out.push(Said {
                        text: told.take().unwrap_or(read),
                        signs: std::mem::take(&mut signs),
                    });
                }
                "Do" => {
                    let Value::Name(name) = &pile[0] else { panic!() };
                    let form = resources.get("XObject").get(name);
                    self.walk(self.stream(form), self.at(form).get("Resources"), own, out);
                }
                _ => assert!(KNOWN.contains(&&*word), "« {word} » n'est pas un ordre"),
            }
            pile.clear();
        }
        assert!(stack.is_empty(), "un « q » reste ouvert");
        assert!(pile.is_empty() && !is_text && told.is_none());
    }

    /// Tout ce que le fichier contient, ouvert : de quoi y chercher une valeur, quelle que soit la façon de l'écrire.
    pub fn everything(&self) -> Vec<u8> {
        let mut out = format!("{:?}", self.trailer).into_bytes();
        for (value, stream) in &self.objects {
            out.extend(format!("{value:?}").bytes());
            out.extend(stream);
        }
        out
    }
}

/// Les ordres qui ne changent ni le texte, ni sa place.
const KNOWN: [&str; 24] = [
    "EMC", "gs", "rg", "RG", "w", "J", "j", "M", "d", "m", "l", "c", "h", "f", "f*", "S", "B", "B*", "cs",
    "CS", "scn", "SCN", "n", "W",
];
