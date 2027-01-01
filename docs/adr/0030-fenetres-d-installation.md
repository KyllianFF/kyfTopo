# 30. Les fenêtres d'installation

**Statut :** accepté, 1er janvier 2027. « Pour moi » seulement.

**Décision.** `kyf_setup` contient deux programmes, `installateur.exe` et `desinstaller.exe` : les planches 5A, 5B et 5C, et un mode sans fenêtre ([docs/installation-silencieuse.md](../installation-silencieuse.md)). Le travail reste au moteur ([ADR 24](0024-moteur-d-installation.md)). Aucune dépendance nouvelle.

- **« Pour tous » n'est pas dans la fenêtre**, même grisé, tant que sa partie élevée n'existe pas. Une installation « Pour tous » déjà là est reconnue, et rien n'est fait.
- **Chaque programme est une machine sans fenêtre** (`setup`, `leaving`) : elle demande des tâches et écoute des réponses. Les essais y jouent le moteur. Le texte de chaque page est une feuille (`sheet`), que `view` dessine, la même pour les deux.
- **Le moteur a son fil.** La fenêtre ne l'attend jamais. La croix annule puis attend que tout soit remis ; un retrait commencé va au bout.
- **kyfTopo ouvert.** La fenêtre attend et reprend seule. Personne n'est fermé de force.
- **« Taille du texte » de Windows** agrandit toute la fenêtre, comme un zoom. Le plan, le titre et la barre grandissent moins, pour laisser la place au texte.
- **Lancé « en tant qu'administrateur », rien ne se fait.** L'installation irait dans le mauvais compte, ou avec des droits inutiles. Un compte dont Windows ne sépare pas les droits n'a pas d'autre façon de le lancer : il passe.
- **Le contenu est compressé dans l'installateur** (Deflate), avec le SHA-256 de chaque fichier. Il se décompresse en mémoire et se compare avant toute écriture. L'installateur tient son propre fichier jusqu'à la fin.
- **`cargo xtask paquet`** compile l'application et le désinstallateur, les compresse, puis compile l'installateur qui les contient. Compilé sans lui, l'installateur est vide : il le dit et n'installe rien.
  - Les chemins du poste sont remplacés (`--remap-path-prefix`). Un programme qui contient encore le chemin d'un compte, ou son nom, est refusé. L'auteur a ses droits : sa mention, l'adresse du dépôt et l'éditeur écrit dans le registre passent.
  - Rien n'est signé, envoyé ni publié.
- **La CI garde l'installateur et son empreinte** dans son cache, sous le numéro du passage. Le dépôt n'emploie pas d'action pour les offrir sur la page du contrôle.

**Exigences de sécurité, pour « Pour moi ».** « Chez GitHub » : l'essai installe ou ouvre une fenêtre, et ne tourne que là ; `vrai_installateur` et `les_vrais_programmes` n'y ont pas encore tourné. « Pas encore » : écrit, sans essai qui le prouve.

| | Exigence | Essai |
| --- | --- | --- |
| E1 | Bibliothèques de System32 seules | `programmes::ils_ne_cherchent_leurs_bibliotheques_que_dans_system32` ; chez GitHub, `les_vrais_programmes`. La copie du désinstallateur, avec sa fenêtre : pas encore |
| E5 | Rien dans `%TEMP%`, installateur tenu | chez GitHub, `vrai_installateur` |
| E6 | Retirer sans déborder | `inventory::un_inventaire_change_n_ajoute_rien`, `retirer::ce_qui_n_est_pas_a_nous_reste` ; chez GitHub, `vrai_poste` |
| E8 | Dossier convenable | `place::un_chemin_se_lit_ou_se_refuse`, `installer::un_dossier_qui_ne_convient_pas_est_refuse`, `windows::un_dossier_ouvert_aux_autres_se_refuse`. Un second compte réel : pas encore |
| E9 | Écriture relue, place d'abord | `arrets::un_octet_change_arrete_tout`, `installer::la_place_se_verifie_avant_tout`, `parcel::un_paquet_abime_ne_s_ouvre_pas` |
| E10 | Une coupure se répare | `arrets::une_coupure_a_chaque_operation_se_repare_ou_se_retire` ; chez GitHub, `vrai_poste` et `vrai_installateur` |
| E11 | Annuler remet tout | `installer::annuler_remet_tout_a_chaque_etape`, `setup::la_croix_annule_puis_ferme` ; chez GitHub, `vrai_poste`. La fin de la séance Windows : pas encore |
| E12 | Version ouverte ou plus récente | `installer::kyftopo_rouvert_au_dernier_instant_arrete_tout`, `setup::ouvert_on_attend_et_cela_reprend_tout_seul` ; chez GitHub, `vrai_installateur`. Ouvert dans une autre séance : pas encore |
| E13 | Registre, liste fermée | `entries::la_liste_est_fermee` ; chez GitHub, `vrai_poste` |
| E14 | Commandes entre guillemets | `entries::les_commandes_sont_entre_guillemets`. Un fichier nommé `--option`, ouvert pour de vrai : pas encore |
| E15 | Données gardées, brouillons recomptés | `leaving::les_donnees_restent_tant_que_l_on_ne_decoche_pas`, `leaving::des_brouillons_nouveaux_se_montrent_avant_de_partir`, `vrai_disque::un_travail_jamais_montre_ne_s_efface_pas` ; chez GitHub, `vrai_poste` |
| E16 | Le désinstallateur s'efface | chez GitHub, `vrai_poste` et `vrai_installateur`, sans fenêtre. Avec sa fenêtre : pas encore |
| E18 | Une seule installation | `installer::une_installation_pour_tous_est_reconnue`. L'autre ordre viendra avec « Pour tous » : pas encore |
| E19 | Refusé en administrateur | `setup::sans_paquet_ou_en_administrateur_il_ne_regarde_rien`, `leaving::rien_a_retirer_ou_en_administrateur_il_le_dit`. Pour de vrai : seulement si la machine de GitHub lance ses essais ainsi |
| E20 | Même travail, empreinte, ni chemin ni compte | `paquet::un_programme_qui_dit_d_ou_il_vient_est_refuse`, puis le contrôle des trois programmes à chaque paquet. Empreinte publiée et attestation : pas encore, rien n'est publié |

Les codes de sortie et les mots de la ligne de commande : `words::un_mot_de_travers_n_installe_rien`, et `vrai_installateur` chez GitHub pour les codes 0, 2, 4, 5, 7 et 13.

**Ce qu'on y perd.**

- L'installateur porte son propre moteur de fenêtre : il pèse le poids d'un second programme.
- Le nom du compte est cherché tel quel. Coupé ou chiffré dans un programme, il ne se verrait pas.
- Sans signature, Windows peut avertir ou bloquer.
