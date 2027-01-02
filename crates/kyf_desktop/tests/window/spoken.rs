//! Ce que Windows dit de chaque élément, relevé à chaque image de chaque essai : sans nom, un lecteur d'écran n'en dit rien. L'essai
//! échoue quand sa fenêtre s'en va ; en pleine image, egui tient ses verrous, et le programme s'arrêterait net.
//! L'installateur emploie aussi ce fichier.

use eframe::egui::accesskit::{Node, Role};
use eframe::egui::{Context, FullOutput, Plugin};
use std::collections::BTreeSet;

/// À donner à une fenêtre d'essai avant sa première image.
pub fn listen(ctx: &Context) {
    ctx.add_plugin(Listener::default());
}

#[derive(Default)]
struct Listener(BTreeSet<String>);

impl Drop for Listener {
    fn drop(&mut self) {
        assert!(
            self.0.is_empty() || std::thread::panicking(),
            "sans nom : {:#?}",
            self.0
        );
    }
}

impl Plugin for Listener {
    fn debug_name(&self) -> &'static str {
        "noms des éléments"
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        let tree = output.platform_output.accesskit_update.as_ref();
        let nodes = tree.iter().flat_map(|tree| &tree.nodes);
        let mute = nodes.map(|(_, node)| node).filter(|node| is_mute(node));
        self.0.extend(mute.map(|node| format!("{node:?}")));
    }
}

/// Vrai si cet élément n'a pas de nom. Le texte d'un simple `Label` est dans sa valeur, et sert de nom ; celui de tout autre élément,
/// un titre compris, n'en sert pas (`accesskit_consumer::Node::label_comes_from_value`).
pub fn is_mute(node: &Node) -> bool {
    let is_blank = |text: Option<&str>| text.is_none_or(|text| text.trim().is_empty());
    let has_no_name = match node.role() {
        // Ce qui ne fait que ranger les autres, et les barres de défilement d'egui : elles n'ont pas de texte, et un lecteur d'écran
        // suit le contenu sans elles.
        Role::GenericContainer
        | Role::Window
        | Role::ScrollView
        | Role::ScrollBar
        | Role::TextRun
        | Role::Tooltip => false,
        // Une annonce existe avant d'avoir quelque chose à dire.
        Role::Status => is_blank(node.label()) && !is_blank(node.value()),
        Role::Label => is_blank(node.value()) && is_blank(node.label()),
        _ => is_blank(node.label()) && node.labelled_by().is_empty(),
    };
    has_no_name && !node.is_hidden()
}
