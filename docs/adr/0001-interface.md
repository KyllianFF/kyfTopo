# 1. Interface : egui

**Statut :** accepté, 29 décembre 2026, après le lot 1.

**Contexte.** L'application doit être entièrement en Rust, accessible, nette et fluide sur de grands schémas.

**Décision.** egui et eframe. Le plan est décrit par une scène à nous, que l'écran, le SVG, le PNG et le PDF partagent. Un seul crate connaît la bibliothèque.

**Écarté.** Slint reste le second choix (licence à mention ou GPL, langage à part). Tauri est écarté : l'interface serait une page web.

**À vérifier au lot 1.** Fluidité avec 3 000 équipements et 5 000 câbles, netteté du texte à tous les zooms, touches mortes, Narrateur. Un échec fait revoir cette décision.

**Relevé du lot 1.** Fluidité tenue avec une carte graphique, pas sans ; netteté tenue ([mesures](../mesures/lot-1-fluidite.md)). Le programme a ensuite été essayé à la main, sans problème signalé. Restent à relever, sans bloquer : la fluidité sur une puce intégrée et le Narrateur.
