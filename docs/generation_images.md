# Service de Génération d'Images

Le service de génération d'images (`src/services/image_service.rs`) crée dynamiquement des visuels haute fidélité pour les profils Discord et Minecraft. La carte de dresseur Cobblemon est dessinée par `src/services/trainer_card.rs` et la rétrospective par `src/services/retrospective_card.rs`, avec le même cache.

---

## Logique de Caching

Le service utilise un cache intelligent pour minimiser l'utilisation du CPU et de la bande passante.

1.  **Organisation** : Les images sont stockées dans `generated_images/` dans des sous-dossiers spécifiques (`discord_summary/`, `retrospective/`, `minecraft_summary/` ou `trainer_card/`) par identifiant unique (`discord_id` ou `account_id`).
2.  **Hash de Contenu** : Un hash SHA-256 est généré à partir de **toutes les données** du profil (pseudo, statistiques, badges, serveurs).
3.  **Vérification** : Si le fichier `{hash}.png` existe, il est servi immédiatement.
4.  **Écriture atomique** : le PNG temporaire est finalisé avant publication. Les erreurs remontent au client ; les versions précédentes restent disponibles pour les téléchargements concurrents.
5.  **Dernière carte** : `GET /api/discord-summary/me` renvoie la dernière carte Discord déjà générée (`204` s’il n’y en a pas) et `GET /api/minecraft/accounts/me` celles de chaque compte lié (`card` et `trainer_card`), sans rien générer. `generated_at` vient de la date de modification du fichier ; une nouvelle demande la met à jour, même si les données n’ont pas changé. Cette date doit donc être conservée lors d’une copie de `generated_images/`.

---

## Fonctionnalités par Profil

### 1. Résumé Discord
- **Avatar** : Cercle antialiasé avec bordure.
- **Stats** : Messages envoyés et Temps vocal.
- **Spécificités** : Affiche le "Meilleur ami Loutre" (le joueur avec qui vous avez passé le plus de temps en vocal) et vos rôles préférés.

### 2. Résumé Minecraft
- **Avatar** : Tête du joueur, issue du fichier `head` PocketBase lorsqu'il est rempli, sinon de mc-heads.net (via son UUID).
- **Stats** : Playtime, Distance (en blocs), Blocs minés/posés, Morts et Kills.
- **Spécificités** : Affiche les **3 serveurs préférés** sous forme de badges colorés selon la couleur du serveur dans la base de données.

### 3. Carte de dresseur Cobblemon
`POST /api/minecraft/trainer-card/{uuid}` ; `404` si le joueur n’a aucune ligne `cobblemon_stats`.
- **Monde** : celui de la ligne `cobblemon_stats` mise à jour le plus récemment. Pokédex, captures et combats en viennent ; le temps de jeu et les morts viennent de `players_stats` pour ce même serveur.
- **Skin** : personnage entier en 3D, dessiné par `skin_render::render_body` depuis le fichier `skin` de PocketBase, sinon depuis mc-heads.net. Bras fins, couches extérieures et anciens skins 64x32 sont gérés.
- **Choix** : le corps JSON facultatif `{"party": [...], "stats": [...], "color": "..."}` fixe les six places (`pokemon_uuid`, ou `null` pour une place vide), cinq stats au plus et la couleur. Il est gardé dans `generated_images/trainer_card/{uuid}/choice.json` et sert aux générations suivantes sans corps. Un Pokémon relâché depuis laisse une place vide.
- **Équipe** : sans choix (`party` absent ou `null`), les lignes `cobblemon_pokemon` dont `location` vaut `party`. Les sprites viennent de play.pokemonshowdown.com : la forme exacte, sinon l’espèce. Une espèce ajoutée par le serveur n’a pas de sprite et affiche une Poké Ball.
- **Numéro** : tiré des quatre premiers caractères de l’UUID, donc toujours le même.
- **Image manquante** : la carte est publiée sans elle, et la demande suivante essaie de nouveau.

### 4. Rétrospective Antre des Loutres 2026
`POST /api/discord/retrospective/me` ; `404` si le membre n’a rien en 2026 : ni activité datée, ni partie, ni connexion, ni Cobblemon, ni screenshot.
- **Dessin** : 1680 px de large, 1746 px de haut au complet. La carte reprend le style du site de L’Antre des Loutres (cartes sombres arrondies, avatars cerclés, screenshots crédités) avec les couleurs de Mateloutre et de Moustillon de `public/theme.css` : panneaux bleus, chiffres crème, pseudos et détails bleu clair. Les pseudos sont en Lilita One (`public/font/LilitaOne-Regular.ttf`, licence OFL à côté), ou en Arial si un caractère y manque. Mateloutre et sa pancarte (`public/retrospective/2026.webp`), qui sert de titre, ses émotes (`public/retrospective/emotes/`) et le logo de L’Antre des Loutres en bas de la carte (`public/retrospective/logo.webp`) sont intégrés au binaire. Les émotes ont leur propre licence, dans le même dossier.
- **Stats marquantes de l’année** (`discord_stats`) : six stats Discord au plus : temps vocal, messages, record en vocal, jours actifs, salon texte et salon vocal préférés.
- **Moment Loutrement iconique** (`iconic_stats`, calculs dans `highlights` de `src/services/discord_activity.rs`) : journée la plus active, plus longue série de jours d’affilée, jour de la semaine préféré et mois le plus actif. Messages et vocal sont additionnés : un message compte comme trois minutes de vocal (`MESSAGE_HOURS`). La journée et le jour de la semaine ne comptent que depuis le 24 mai 2026, car les jours importés avant peuvent en regrouper plusieurs. Un moment qui n’a pas de sens (un seul jour actif, moins de sept jours pour le jour préféré, un seul mois) n’est pas affiché. Dessous, le nombre de salons fréquentés, texte et vocal, et les trois plus actifs (`busiest_channels`), classés avec la même règle ; il en faut au moins deux.
- **Jeux Mateloutre** (`game_stats`) et **Minecraft** (`minecraft_stats`) : quatre chiffres par ligne quand ils sont côte à côte, sur deux lignes s’il y en a plus. Si un seul des deux existe, il prend toute la largeur. Minecraft montre aussi les morts par heure de jeu, le mob le plus tué (`mobs_killed`), l’objet le plus fabriqué (`items_crafted`) et l’outil le plus cassé (`items_broken`, sans les armures). Leurs noms français sont dans `src/services/minecraft_names.rs` ; un objet de mod inconnu garde les mots de son identifiant.
- **Gang de loutres** : les quatre membres rencontrés en vocal le plus grand nombre de jours de l’année (`vocal_with`), avec leur avatar. Le bot n’enregistre pas la durée passée ensemble : seuls les jours comptent. Un membre absent de `discord_users` garde le nom enregistré et une pastille avec son initiale.

Les données suivantes sont toutes calculées, même celles que le dessin actuel n’affiche pas :
- **PokéDeviner** (`pokedeviner_stats`, année de `created`) : parties, Pokémon trouvés (`success_at` rempli), essais en moyenne sur les Pokémon trouvés, meilleure partie et taux de réussite.
- **PokéSilhouette** : silhouettes trouvées, victoires (`rank` 1), temps moyen et record depuis `pokesilhouette_scores` ; parties lancées et trouvées depuis `pokesilhouette_games` (`host`). L’année est celle de `started_at` de la partie. Les calculs des deux jeux sont dans `src/services/mini_games.rs`.
- **Connexions** : lignes `player_connections_logs` de l’année (`logged_at`) pour les comptes Minecraft liés, avec le nombre de jours et de serveurs, et le serveur le plus visité. Le journal commence le 24 mai 2026. La partie Minecraft n’existe que si un compte Minecraft est lié.
- **Minecraft** (`players_stats`) : temps de jeu, blocs, mobs, morts et distance, additionnés sur **tous** les mondes des comptes liés. Ce sont des totaux depuis l’ouverture de chaque monde, que PocketBase ne découpe pas par année : ils dépassent 2026, et la carte l’indique. Ils ne suffisent pas à eux seuls pour obtenir une carte.
- **Cobblemon** (`cobblemon_stats`, année de `created`) : captures, shiny, combats, évolutions et échanges additionnés sur les mondes, meilleur Pokédex, type le plus capturé. L’équipe (`cobblemon_pokemon`, `location` = `party`) est l’équipe actuelle du monde qui a le plus de captures. Ces compteurs sont aussi des totaux par monde.
- **Screenshots** : nombre de lignes `player_screenshots` du membre (`discord_users`) dont `created_at` est en 2026, et jusqu’à trois de ces images tirées au hasard à chaque demande, avec leur nom et leur serveur. Elles se partagent la largeur : une image seule est recadrée en bandeau. Une image téléchargée peut faire 32 Mio et 8192 px de côté.
- **Données absentes** : une case sans rien à montrer n’est pas dessinée et la carte est plus courte. Sans aucune case sous les stats Discord, le pseudo prend leur place à côté de la pancarte. Sans screenshots, la pancarte est à droite des autres cases.
- **Noms** : les emojis absents de la police sont retirés des pseudos et des salons.
- **Autre année** : l’année est écrite sur la pancarte. Il faut une nouvelle illustration et changer `YEAR` et `ARTWORK`.

---

## Détails Techniques du Dessin

- **Moteur** : Utilise les crates `image` (pixels) et `rusttype` (typographie).
- **Formatage** : Les grands nombres sont formatés avec des espaces (ex: `1 250 000`) pour une lecture optimale.
- **Pills (Badges)** : Les étiquettes de serveurs ou de rôles gèrent le retour à la ligne automatique pour ne pas dépasser de l'image.
- **Couleurs** : Support complet des codes HEX pour les bordures et accents.

---

## Exemples du site

`public/examples/discord.png`, `minecraft.png`, `trainer.png` et `retrospective.png` sont produits par ce service avec des données fictives. Après un changement du rendu, les régénérer avec :

```
cargo test regenerate_public_examples -- --ignored
cargo test regenerate_trainer_example -- --ignored
cargo test regenerate_retrospective_example -- --ignored
```

---

## URLs protégées
Les chemins retournés par l'API sont prêts à être utilisés dans un tag `<img>` :
`/generated_images/minecraft_summary/{uuid}/{hash}.png`

Images require the owner or administrator session. Cache-Control: no-store.
