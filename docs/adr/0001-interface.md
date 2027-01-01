# 1. Interface : egui

**Statut :** accepté, 29 décembre 2026, après le lot 1.

**Contexte.** L'application doit être entièrement en Rust, accessible, nette et fluide sur de grands schémas.

**Décision.** egui et eframe. Le plan est décrit par une scène à nous, que l'écran, le SVG, le PNG et le PDF partagent. Seuls les crates de fenêtre connaissent la bibliothèque : [ADR 3](0003-couches.md).

**Écarté.** Slint reste le second choix (licence à mention ou GPL, langage à part). Tauri est écarté : l'interface serait une page web.

**À vérifier au lot 1.** Fluidité avec 3 000 équipements et 5 000 câbles, netteté du texte à tous les zooms, touches mortes, Narrateur. Un échec fait revoir cette décision.

**Relevé du lot 1.** Fluidité tenue avec une carte graphique, pas sans ; netteté tenue ([mesures](../mesures/lot-1-fluidite.md)). Le programme a ensuite été essayé à la main, sans problème signalé. Restent à relever, sans bloquer : la fluidité sur une puce intégrée et le Narrateur.

**Le lecteur d'écran n'est compilé que sous Windows**, seul système livré (1er janvier 2027). Sous Linux, il amène zbus 5, que signale l'avis RUSTSEC-2026-0752. Avant toute version pour Linux : remettre `accesskit` d'eframe, vérifier que l'avis est corrigé, essayer avec Orca. Une version à livrer refuse de se compiler ailleurs que sous Windows, pour que personne ne l'oublie. `Cargo.lock` nomme encore zbus : un outil qui ne lit que ce fichier continuera de le signaler.
