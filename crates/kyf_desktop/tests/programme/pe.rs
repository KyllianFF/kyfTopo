//! Lire un programme Windows sans le lancer : ce qu'il importe, où il le cherche, et ses ressources.

use std::ops::Range;
use std::path::Path;

/// Un programme de 64 bits, tenu en mémoire.
pub struct Program {
    bytes: Vec<u8>,
    /// Pour chaque partie : ses adresses une fois chargée, et sa place dans le fichier.
    sections: Vec<(Range<usize>, usize)>,
    /// La table des dossiers : où commence chacun, et sa taille.
    folders: usize,
}

const IMPORTS: usize = 1;
const RESOURCES: usize = 2;
const SETTINGS: usize = 10;
const LATE_IMPORTS: usize = 13;
/// La place de `DependentLoadFlags` dans IMAGE_LOAD_CONFIG_DIRECTORY64.
const SEARCH: usize = 78;

impl Program {
    pub fn read(path: &Path) -> Self {
        let bytes = std::fs::read(path).unwrap();
        let mut program = Self {
            bytes,
            sections: Vec::new(),
            folders: 0,
        };
        let head = program.long(0x3c);
        assert_eq!(&program.bytes[head..head + 4], b"PE\0\0");
        let count = program.half(head + 6);
        let optional = head + 24;
        assert_eq!(program.half(optional), 0x20b, "un programme de 64 bits");
        program.folders = optional + 112;
        let table = optional + program.half(head + 20);
        for at in (0..count).map(|number| table + 40 * number) {
            let (start, size) = (program.long(at + 12), program.long(at + 16));
            program
                .sections
                .push((start..start + size, program.long(at + 20)));
        }
        program
    }

    /// Les bibliothèques importées, au lancement ou au premier appel, en minuscules.
    pub fn imports(&self) -> Vec<String> {
        let mut names = Vec::new();
        for (folder, size, name) in [(IMPORTS, 20, 12), (LATE_IMPORTS, 32, 4)] {
            let Some(start) = self.folder(folder) else {
                continue;
            };
            let all = (0..).map(|number| self.long(start + size * number + name));
            names.extend(
                all.take_while(|name| *name != 0)
                    .map(|name| self.text(self.place(name))),
            );
        }
        names
    }

    /// Où Windows cherche ce qu'importe le programme : 0 pour partout, 0x800 pour System32 seul.
    pub fn search(&self) -> usize {
        self.half(self.search_place())
    }

    /// Le même programme, qui cherche ailleurs.
    pub fn with_search(mut self, flags: u16) -> Vec<u8> {
        let at = self.search_place();
        self.bytes[at..at + 2].copy_from_slice(&flags.to_le_bytes());
        self.bytes
    }

    fn search_place(&self) -> usize {
        self.folder(SETTINGS).unwrap() + SEARCH
    }

    /// Chaque ressource : son type, son numéro et son contenu.
    pub fn resources(&self) -> Vec<(usize, usize, &[u8])> {
        let root = self.folder(RESOURCES).unwrap();
        let mut found = Vec::new();
        for (kind, names) in self.entries(root, root) {
            for (number, languages) in self.entries(root, names) {
                for (_, leaf) in self.entries(root, languages) {
                    let (start, size) = (self.place(self.long(leaf)), self.long(leaf + 4));
                    found.push((kind, number, &self.bytes[start..start + size]));
                }
            }
        }
        found
    }

    /// Le numéro de chaque entrée d'un niveau de l'arbre des ressources, et où elle mène.
    fn entries(&self, root: usize, level: usize) -> Vec<(usize, usize)> {
        let count = self.half(level + 12) + self.half(level + 14);
        let entries = (0..count).map(|number| level + 16 + 8 * number);
        entries
            .map(|at| (self.long(at), root + (self.long(at + 4) & 0x7fff_ffff)))
            .collect()
    }

    fn folder(&self, number: usize) -> Option<usize> {
        let start = self.long(self.folders + 8 * number);
        (start != 0).then(|| self.place(start))
    }

    /// La place dans le fichier de ce que Windows met à cette adresse.
    fn place(&self, address: usize) -> usize {
        let (range, file) = self
            .sections
            .iter()
            .find(|(range, _)| range.contains(&address))
            .unwrap();
        address - range.start + file
    }

    fn half(&self, at: usize) -> usize {
        u16::from_le_bytes(self.bytes[at..at + 2].try_into().unwrap()).into()
    }

    fn long(&self, at: usize) -> usize {
        u32::from_le_bytes(self.bytes[at..at + 4].try_into().unwrap()) as usize
    }

    fn text(&self, at: usize) -> String {
        let name = self.bytes[at..].split(|byte| *byte == 0).next().unwrap();
        String::from_utf8_lossy(name).to_lowercase()
    }
}
