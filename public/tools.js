'use strict';
// « Mes cartes » tab of the home page: home.js calls openCards() when it is first opened.
const byId = id => document.getElementById(id);
// An expired session brings the visitor page back, where the sign-in button is.
function sessionExpired(error) {
    if (error.status === 401) globalThis.showSession?.({ authenticated: false });
}
const cardDate = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeStyle: 'short' });
// Cards of the Discord account: what returns the last one, and what generates it.
const discordCards = {
    discord: { latest: 'my_latest_discord_summary', operation: 'create_my_discord_summary' },
    retrospective: { latest: 'my_latest_retrospective', operation: 'create_my_retrospective' }
};
// Cards made for a Minecraft account: where /minecraft/accounts/me keeps the last one, and what generates it.
const accountCards = {
    minecraft: { field: 'card', operation: 'create_minecraft_summary_by_id' },
    trainer: { field: 'trainer_card', operation: 'create_trainer_card' }
};
const cardNames = { discord: 'Carte de profil Discord', retrospective: 'Rétrospective Antre des Loutres 2026', minecraft: 'Carte de profil Minecraft', trainer: 'Carte de dresseur Cobblemon' };
const examples = Object.fromEntries(Object.keys(cardNames).map(kind => [kind, [...byId(kind + '-result').children]]));
// Accounts without the data a card is about.
const missingData = { trainer: 'Ce compte n’a pas encore de données Cobblemon.', retrospective: 'Rien d’enregistré pour vous en 2026.' };
let accounts = [];

// Shows a generated card with its date, or the example when there is none yet.
function showCard(kind, card) {
    const output = byId(kind + '-result');
    byId(kind + '-generate').textContent = card ? 'Actualiser ma carte' : 'Générer ma carte';
    if (!card) return output.replaceChildren(...examples[kind]);
    const url = OAPI.imageURL(card.url, location.origin);
    const image = document.createElement('img');
    image.alt = cardNames[kind];
    // The retrospective is shorter without some of its rows: the real size applies once loaded.
    [image.width, image.height] = kind === 'retrospective' ? [1680, 1746] : [1100, 650];
    image.addEventListener('error', () => { byId(kind + '-status').textContent = 'L’aperçu de la carte est indisponible. Essayez de l’actualiser.'; });
    image.src = url;
    const date = document.createElement('p');
    date.textContent = 'Générée le ' + cardDate.format(new Date(card.generated_at));
    const link = document.createElement('a');
    link.href = url;
    link.textContent = 'Ouvrir en grand';
    link.target = '_blank';
    const download = document.createElement('a');
    download.href = url;
    download.download = 'carte-' + kind + '.png';
    download.textContent = 'Télécharger';
    const links = document.createElement('p');
    links.append(download, link);
    output.replaceChildren(image, date, links);
}
async function openCards(isAdmin) {
    // Dimmed meanwhile: the example must not pass for the member's own card.
    const load = (kinds, task) => {
        const outputs = kinds.map(kind => byId(kind + '-result'));
        outputs.forEach(output => output.setAttribute('aria-busy', 'true'));
        return task.finally(() => outputs.forEach(output => output.removeAttribute('aria-busy')));
    };
    await Promise.all([...Object.keys(discordCards).map(kind => load([kind], loadDiscordCard(kind))), load(Object.keys(accountCards), loadMinecraftAccounts(isAdmin))]);
}
async function loadDiscordCard(kind) {
    try {
        showCard(kind, await OAPI.request(await OAPI.route(discordCards[kind].latest)));
    } catch (error) {
        sessionExpired(error);
        byId(kind + '-status').textContent = 'Votre dernière carte n’a pas pu être chargée. ' + error.message;
    }
}
async function loadMinecraftAccounts(isAdmin) {
    let failed = false;
    try {
        accounts = await OAPI.request(await OAPI.route('my_accounts'));
        if (!Array.isArray(accounts)) throw new Error('Réponse invalide.');
    } catch (error) {
        if (error.status === 401) return sessionExpired(error);
        accounts = [];
        failed = true;
    }
    for (const kind of Object.keys(accountCards)) showAccounts(kind, isAdmin, failed);
}
// Fills the account list of one card and shows the card of the selected account.
function showAccounts(kind, isAdmin, failed) {
    const { field } = accountCards[kind];
    const select = byId(kind + '-account');
    const status = byId(kind + '-status');
    const options = accounts.map(account => [account.uuid, account.playername]);
    if (isAdmin && options.length) options.push(['', 'Autre joueur (UUID)…']);
    select.replaceChildren(...options.map(([value, label]) => {
        const option = document.createElement('option');
        option.value = value;
        option.textContent = label;
        return option;
    }));
    const showManual = () => { byId(kind + '-manual').hidden = !(failed || isAdmin) || Boolean(select.value); };
    const showAccount = () => {
        showManual();
        status.textContent = '';
        if (kind === 'trainer') byId('trainer-compose').href = '#dresseur' + (select.value ? '/' + encodeURIComponent(select.value) : '');
        showCard(kind, accounts.find(account => account.uuid === select.value)?.[field]);
    };
    select.addEventListener('change', showAccount);
    byId(kind + '-choice').hidden = !options.length;
    showAccount();
    if (failed) status.textContent = 'Vos comptes liés n’ont pas pu être chargés. Vous pouvez saisir l’UUID du joueur.';
    else if (!options.length && !isAdmin) {
        status.textContent = 'Aucun compte Minecraft n’est lié à votre compte Discord.';
        byId(kind + '-generate').hidden = true;
    }
}
// Called by the « Carte de dresseur » tab, so both tabs show the same card.
function updateTrainerCard(uuid, card) {
    const account = accounts.find(account => account.uuid === uuid);
    if (!account) return;
    account.trainer_card = card;
    if (byId('trainer-account').value === uuid) showCard('trainer', card);
}
async function generate(kind, operation, params = {}) {
    const button = byId(kind + '-generate');
    const status = byId(kind + '-status');
    button.disabled = true;
    status.textContent = 'Génération en cours…';
    try {
        const card = await OAPI.request(await OAPI.route(operation, params), 'POST');
        const account = accounts.find(account => account.uuid === params.uuid);
        if (account) account[accountCards[kind].field] = card;
        if (kind === 'trainer') globalThis.updateLastTrainerCard?.(params.uuid, card);
        status.textContent = 'Votre carte est à jour.';
        // Another account may have been selected while this one was being generated.
        if (!account || byId(kind + '-account').value === account.uuid) showCard(kind, card);
    } catch (error) {
        status.textContent = (error.status === 404 && missingData[kind]) || error.message;
        sessionExpired(error);
    }
    finally { button.disabled = false; }
}
for (const [kind, { operation }] of Object.entries(discordCards)) byId(kind + '-generate').addEventListener('click', () => generate(kind, operation));
for (const [kind, { operation }] of Object.entries(accountCards)) {
    byId(kind + '-form').addEventListener('submit', event => {
        event.preventDefault();
        const uuid = (byId(kind + '-account').value || byId(kind + '-uuid').value).trim();
        if (!/^(?:[a-f0-9]{32}|[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12})$/i.test(uuid)) {
            byId(kind + '-status').textContent = 'Saisissez un UUID Minecraft valide.';
            return;
        }
        generate(kind, operation, { uuid });
    });
}
