# Interfaces OAPI

Toutes les pages applicatives utilisent `public/theme.css` et une navigation commune.

## Couleurs et thèmes

Les couleurs sont des variables CSS déclarées en tête de `public/theme.css` :

1. **Palettes** : les teintes brutes, `--moustillon-*` et `--mateloutre-*`. C’est le seul endroit où écrire un code couleur.
2. **Thèmes** : les rôles (`--page`, `--band`, `--accent`…), associés à une palette par `[data-theme="mateloutre"]` (sombre, par défaut) et `[data-theme="moustillon"]` (clair).

Le reste de la feuille n’utilise que les rôles. `public/theme.js` applique le thème enregistré avant l’affichage et ajoute le bouton de changement. Pour ajouter un thème : un bloc `[data-theme]` dans le CSS et une entrée dans `themes` de `theme.js`.

## Pages

- `/` : exemples de cartes et liens vers les autres pages.
- `/tools.html` (« Mes cartes ») : cartes Discord et Minecraft, activité Discord. Sans connexion, la page montre des exemples fictifs ; connecté, le joueur choisit parmi ses comptes liés (`GET /api/minecraft/accounts/me`). La saisie d’un UUID est réservée aux administrateurs ou au cas où cette liste est indisponible.
- `/explorer.html` : catalogue issu de `/api-docs/openapi.json`, filtrable par texte, méthode et catégorie. Une route ouverte montre ses paramètres et ses réponses ; les routes GET fixes peuvent être testées.
- `/monitoring.html` : états groupés, actualisés toutes les 30 secondes.

`public/session.js` est commun à toutes les pages. Il affiche le compte et la déconnexion dans l’en-tête, et signale un échec de connexion. Il précharge aussi l’état des services toutes les 60 secondes, dans le `sessionStorage` de l’onglet : la page de monitoring s’ouvre déjà remplie, puis s’actualise. Un état de plus de 5 minutes n’est pas réutilisé.

Les images de `public/examples/` sont décrites dans [generation_images.md](generation_images.md).

La page « Mes cartes » découvre les routes de génération depuis les `operationId` du schéma OpenAPI, afin de respecter les chemins configurés côté serveur. Les actions utilisent le cookie de session ; aucune clé de service n’est demandée dans l’interface. Les aperçus de cartes acceptent uniquement les URL de même origine sous `/generated_images/`.

L’explorateur n’exécute pas les routes POST ni les navigations OAuth. Les autorisations restent contrôlées par le serveur pour chaque appel. Swagger et son schéma restent publics comme dans la configuration existante ; ils décrivent les contrats des routes et ne contiennent pas les valeurs des secrets d’environnement.

Validation : `node --test tests/*.test.cjs` et `cargo check --locked`.
