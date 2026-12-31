# Interfaces OAPI

Toutes les pages applicatives utilisent `public/theme.css` et une navigation commune.

## Couleurs et thèmes

Les couleurs sont des variables CSS déclarées en tête de `public/theme.css` :

1. **Palettes** : les teintes brutes, `--moustillon-*` et `--mateloutre-*`. C’est le seul endroit où écrire un code couleur.
2. **Thèmes** : les rôles (`--page`, `--band`, `--accent`…), associés à une palette par `[data-theme="mateloutre"]` (sombre, par défaut) et `[data-theme="moustillon"]` (clair).

Le reste de la feuille n’utilise que les rôles. `public/theme.js` applique le thème enregistré avant l’affichage et ajoute le bouton de changement. Pour ajouter un thème : un bloc `[data-theme]` dans le CSS et une entrée dans `themes` de `theme.js`.

## Pages

- `/` : deux accueils dans la même page. Un visiteur voit les exemples de cartes. Un membre connecté voit son profil, avec des onglets. **Activité** (`/#activite`) : avatar, rôle, totaux, salons favoris, activité des 30 derniers jours et records, lus par `public/home.js` depuis `GET /api/discord/stats/me`.
  **Mes cartes** (`/#cartes`, `public/tools.js`) : cartes Discord, rétrospective 2026, Minecraft et carte de dresseur Cobblemon. La dernière carte générée est affichée avec sa date ; sans carte, un exemple fictif la remplace. Le joueur choisit parmi ses comptes liés (`GET /api/minecraft/accounts/me`). La saisie d’un UUID est réservée aux administrateurs ou au cas où cette liste est indisponible. L’ancienne adresse `/tools.html` redirige vers cet onglet.
  **Carte de dresseur** (`/#dresseur`, `public/dresseur.js`) : composition de la carte de dresseur. `GET /api/minecraft/trainer-card/{uuid}` fournit les Pokémon, les stats déjà mises en forme, les couleurs, le skin en 3D et le dernier choix. L’aperçu HTML reprend les proportions de l’image finale : un changement de dessin dans `trainer_card.rs` est à reporter dans la section 9 de `theme.css`. `/#dresseur/{uuid}` ouvre l’onglet sur un compte précis ; un administrateur peut y mettre l’UUID d’un autre joueur. Les sprites sont chargés par le navigateur depuis play.pokemonshowdown.com.
- `/explorer.html` : catalogue issu de `/api-docs/openapi.json`, filtrable par texte, méthode et catégorie. Une route ouverte montre ses paramètres et ses réponses ; les routes GET fixes peuvent être testées.
- `/monitoring.html` : états groupés, actualisés toutes les 30 secondes.

Pour ajouter un onglet dans `public/index.html` : un lien `<a href="#nom" data-tab="nom">` dans `#tabs` et un bloc `<div class="member tab-panel" data-tab="nom" hidden>`. Si son contenu doit être chargé, ajouter une fonction dans `openers` de `home.js` : elle est appelée une seule fois, à la première ouverture.

L’attribut `data-member` de `<html>` choisit l’accueil affiché (classes `guest` et `member`). `session.js` le met à jour avec la session et le mémorise dans le `localStorage`, pour que `theme.js` l’applique dès le chargement. Il ne sert qu’à l’affichage : les données restent protégées par la session.

`public/session.js` est commun à toutes les pages. Il affiche le compte et la déconnexion dans l’en-tête, et signale un échec de connexion. Il précharge aussi l’état des services toutes les 60 secondes, dans le `sessionStorage` de l’onglet : la page de monitoring s’ouvre déjà remplie, puis s’actualise. Un état de plus de 5 minutes n’est pas réutilisé.

Les images de `public/examples/` sont décrites dans [generation_images.md](generation_images.md).

L’accueil découvre les routes de génération depuis les `operationId` du schéma OpenAPI, afin de respecter les chemins configurés côté serveur. Les actions utilisent le cookie de session ; aucune clé de service n’est demandée dans l’interface. Les aperçus de cartes acceptent uniquement les URL de même origine sous `/generated_images/`.

L’explorateur n’exécute pas les routes POST ni les navigations OAuth. Les autorisations restent contrôlées par le serveur pour chaque appel. Swagger et son schéma restent publics comme dans la configuration existante ; ils décrivent les contrats des routes et ne contiennent pas les valeurs des secrets d’environnement.

Validation : `node --test tests/*.test.cjs` et `cargo check --locked`.
