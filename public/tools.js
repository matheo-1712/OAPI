'use strict';
// « Mes cartes » tab of the home page: home.js calls openCards() when it is first opened.
const byId = id => document.getElementById(id);
// An expired session brings the visitor page back, where the sign-in button is.
function sessionExpired(error) {
    if (error.status === 401) globalThis.showSession?.({ authenticated: false });
}
const cardDate = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeStyle: 'short' });
const examples = Object.fromEntries(['discord', 'minecraft'].map(kind => [kind, [...byId(kind + '-result').children]]));
let accounts = [];

// Shows a generated card with its date, or the example when there is none yet.
function showCard(kind, card) {
    const output = byId(kind + '-result');
    byId(kind + '-generate').textContent = card ? 'Actualiser ma carte' : 'Générer ma carte';
    if (!card) return output.replaceChildren(...examples[kind]);
    const url = OAPI.imageURL(card.url, location.origin);
    const image = document.createElement('img');
    image.alt = 'Carte de profil ' + (kind === 'discord' ? 'Discord' : 'Minecraft');
    image.width = 1100;
    image.height = 650;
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
    const outputs = Object.keys(examples).map(kind => byId(kind + '-result'));
    // Dimmed meanwhile: the example must not pass for the member's own card.
    const load = (output, task) => {
        output.setAttribute('aria-busy', 'true');
        return task.finally(() => output.removeAttribute('aria-busy'));
    };
    await Promise.all([load(outputs[0], loadDiscordCard()), load(outputs[1], loadMinecraftAccounts(isAdmin))]);
}
async function loadDiscordCard() {
    try {
        showCard('discord', await OAPI.request(await OAPI.route('my_latest_discord_summary')));
    } catch (error) {
        sessionExpired(error);
        byId('discord-status').textContent = 'Votre dernière carte n’a pas pu être chargée. ' + error.message;
    }
}
async function loadMinecraftAccounts(isAdmin) {
    const select = byId('minecraft-account');
    let failed = false;
    try {
        accounts = await OAPI.request(await OAPI.route('my_accounts'));
        if (!Array.isArray(accounts)) throw new Error('Réponse invalide.');
    } catch (error) {
        if (error.status === 401) return sessionExpired(error);
        accounts = [];
        failed = true;
    }
    const options = accounts.map(account => [account.uuid, account.playername]);
    if (isAdmin && options.length) options.push(['', 'Autre joueur (UUID)…']);
    select.replaceChildren(...options.map(([value, label]) => {
        const option = document.createElement('option');
        option.value = value;
        option.textContent = label;
        return option;
    }));
    const showManual = () => { byId('minecraft-manual').hidden = !(failed || isAdmin) || Boolean(select.value); };
    const showAccount = () => {
        showManual();
        byId('minecraft-status').textContent = '';
        showCard('minecraft', accounts.find(account => account.uuid === select.value)?.card);
    };
    select.addEventListener('change', showAccount);
    byId('minecraft-choice').hidden = !options.length;
    showAccount();
    if (failed) byId('minecraft-status').textContent = 'Vos comptes liés n’ont pas pu être chargés. Vous pouvez saisir l’UUID du joueur.';
    else if (!options.length && !isAdmin) {
        byId('minecraft-status').textContent = 'Aucun compte Minecraft n’est lié à votre compte Discord.';
        byId('minecraft-generate').hidden = true;
    }
}
async function generate(kind, operation, params = {}) {
    const button = byId(kind + '-generate');
    const status = byId(kind + '-status');
    button.disabled = true;
    status.textContent = 'Génération en cours…';
    try {
        const card = await OAPI.request(await OAPI.route(operation, params), 'POST');
        const account = accounts.find(account => account.uuid === params.uuid);
        if (account) account.card = card;
        status.textContent = 'Votre carte est à jour.';
        // Another account may have been selected while this one was being generated.
        if (kind === 'discord' || !account || byId('minecraft-account').value === account.uuid) showCard(kind, card);
    } catch (error) { status.textContent = error.message; sessionExpired(error); }
    finally { button.disabled = false; }
}
byId('discord-generate').addEventListener('click', () => generate('discord', 'create_my_discord_summary'));
byId('minecraft-form').addEventListener('submit', event => {
    event.preventDefault();
    const uuid = (byId('minecraft-account').value || byId('minecraft-uuid').value).trim();
    if (!/^(?:[a-f0-9]{32}|[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12})$/i.test(uuid)) {
        byId('minecraft-status').textContent = 'Saisissez un UUID Minecraft valide.';
        return;
    }
    generate('minecraft', 'create_minecraft_summary_by_id', { uuid });
});
