'use strict';
// « Carte de dresseur » tab of the home page: home.js calls openTrainer() when it is first
// opened. The preview copies the image drawn by the
// server (src/services/trainer_card.rs), which also provides every value and colour.
(() => {
const byId = id => document.getElementById(id);
const PLACES = 6;
const cardDate = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeStyle: 'short' });
const genders = { MALE: ' ♂', FEMALE: ' ♀' };
let options = null;
let uuid = '';
// party is null as long as the card follows the party in game.
let choice = { party: null, stats: [], color: '' };
let tiles = new Map();
// First working address of each sprite, so missing ones are not requested again.
const spriteIndex = new Map();

function element(tag, className, text) {
    const item = document.createElement(tag);
    if (className) item.className = className;
    if (text !== undefined) item.textContent = text;
    return item;
}
function ball() {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
    svg.setAttribute('aria-hidden', 'true');
    use.setAttribute('href', '#ball');
    svg.append(use);
    return svg;
}
// Species added by the server have no public sprite: they show a Poké Ball, as on the card.
function sprite(pokemon) {
    const index = spriteIndex.get(pokemon.id) ?? 0;
    if (index >= pokemon.sprites.length) return ball();
    const image = element('img');
    image.alt = '';
    image.width = image.height = 96;
    image.loading = 'lazy';
    image.referrerPolicy = 'no-referrer';
    image.addEventListener('error', () => {
        spriteIndex.set(pokemon.id, index + 1);
        image.replaceWith(sprite(pokemon));
    });
    image.src = pokemon.sprites[index];
    return image;
}
const find = id => options.pokemon.find(pokemon => pokemon.id === id);
const level = pokemon => 'Niv. ' + pokemon.level + (genders[pokemon.gender] || '');

// The six places of the card, null when empty.
function places() {
    if (choice.party) return Array.from({ length: PLACES }, (_, index) => choice.party[index] ?? null);
    return Array.from({ length: PLACES }, (_, index) => options.pokemon.find(pokemon => pokemon.party_slot === index + 1)?.id ?? null);
}
function togglePokemon(id) {
    const party = places();
    const place = party.indexOf(id);
    const free = party.indexOf(null);
    if (place >= 0) party[place] = null;
    else if (free >= 0) party[free] = id;
    else {
        byId('pokemon-status').textContent = 'Les six places sont prises. Retirez d’abord un Pokémon.';
        return;
    }
    choice.party = party;
    changed();
}
function toggleStat(key) {
    if (choice.stats.includes(key)) choice.stats = choice.stats.filter(stat => stat !== key);
    else if (choice.stats.length < options.max_stats) choice.stats = [...choice.stats, key];
    changed();
}
function changed() {
    byId('save-status').textContent = '';
    draw();
}

function draw() {
    const party = places();
    const color = options.colors.find(item => item.key === choice.color) || options.colors[0];
    for (const part of ['background', 'slot', 'panel', 'mark']) byId('trainer').style.setProperty('--card-' + part, color[part]);
    byId('trainer-stats').replaceChildren(...choice.stats.map(key => {
        const stat = options.stats.find(item => item.key === key);
        const row = element('div');
        row.append(element('dt', '', stat.label), element('dd', '', stat.value));
        return row;
    }));
    byId('trainer-party').replaceChildren(...party.map(id => {
        if (!id) {
            const empty = element('div', 'trainer-slot empty');
            empty.append(ball());
            return empty;
        }
        const pokemon = find(id);
        const slot = element('button', 'trainer-slot' + (pokemon.is_shiny ? ' shiny' : ''));
        slot.type = 'button';
        slot.title = 'Retirer ' + pokemon.name;
        slot.setAttribute('aria-label', slot.title);
        slot.append(sprite(pokemon), element('span', 'slot-name', pokemon.name), element('span', 'slot-level', level(pokemon)));
        slot.addEventListener('click', () => togglePokemon(id));
        return slot;
    }));
    byId('game-party').disabled = !choice.party;

    const chosen = party.filter(Boolean).length;
    byId('pokemon-status').textContent = chosen + ' sur ' + PLACES + (choice.party ? '' : ', comme dans le jeu');
    for (const [id, tile] of tiles) {
        const place = party.indexOf(id);
        tile.setAttribute('aria-pressed', String(place >= 0));
        tile.dataset.place = place >= 0 ? place + 1 : '';
    }
    const full = choice.stats.length >= options.max_stats;
    for (const input of byId('stats').querySelectorAll('input')) {
        input.checked = choice.stats.includes(input.value);
        input.disabled = full && !input.checked;
    }
    for (const input of byId('colors').querySelectorAll('input')) input.checked = input.value === color.key;
}

const plain = text => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
function visiblePokemon() {
    const search = plain(byId('search').value.trim());
    const show = byId('show').value;
    const list = options.pokemon.filter(pokemon =>
        (show === 'all' || (show === 'party' ? pokemon.party_slot : pokemon.is_shiny))
        && plain(pokemon.name + ' ' + pokemon.species).includes(search));
    const sort = byId('sort').value;
    if (sort === 'level') list.sort((a, b) => b.level - a.level);
    if (sort === 'name') list.sort((a, b) => a.name.localeCompare(b.name, 'fr'));
    return list;
}
function filterPokemon() {
    const list = visiblePokemon();
    byId('pokemon').replaceChildren(...list.map(pokemon => tiles.get(pokemon.id)));
    byId('no-pokemon').hidden = list.length > 0;
}
function buildChoices() {
    tiles = new Map(options.pokemon.map(pokemon => {
        const tile = element('button', 'picker-tile' + (pokemon.is_shiny ? ' shiny' : ''));
        tile.type = 'button';
        tile.title = pokemon.species + (pokemon.is_shiny ? ' shiny' : '');
        tile.append(sprite(pokemon), element('span', 'slot-name', pokemon.name), element('span', 'slot-level', level(pokemon)));
        tile.addEventListener('click', () => togglePokemon(pokemon.id));
        return [pokemon.id, tile];
    }));
    byId('stats-help').textContent = options.max_stats + ' au maximum, affichées dans l’ordre où vous les cochez.';
    byId('stats').replaceChildren(...options.stats.map(stat => {
        const label = element('label');
        const input = element('input');
        input.type = 'checkbox';
        input.value = stat.key;
        input.addEventListener('change', () => toggleStat(stat.key));
        label.append(input, element('span', '', stat.label), element('span', 'stat-choice-value', stat.value));
        return label;
    }));
    byId('colors').replaceChildren(...options.colors.map(color => {
        const label = element('label');
        const input = element('input');
        input.type = 'radio';
        input.name = 'color';
        input.value = color.key;
        input.addEventListener('change', () => { choice.color = color.key; changed(); });
        const swatch = element('span', 'swatch');
        swatch.style.setProperty('--card-background', color.background);
        swatch.style.setProperty('--card-panel', color.panel);
        label.append(input, swatch, element('span', '', color.label));
        return label;
    }));
}
function showLastCard(card) {
    byId('last-card').hidden = !card;
    byId('save').textContent = card ? 'Mettre à jour ma carte' : 'Créer ma carte';
    if (!card) return;
    const url = OAPI.imageURL(card.url, location.origin);
    byId('last-date').textContent = 'Dernière carte générée le ' + cardDate.format(new Date(card.generated_at)) + '.';
    byId('download').href = url;
    byId('open').href = url;
}
function sessionExpired(error) {
    if (error.status !== 401) return false;
    // Brings the visitor page back, where the sign-in button is.
    globalThis.showSession?.({ authenticated: false });
    return true;
}

async function openAccount(id) {
    uuid = id;
    byId('editor').hidden = true;
    byId('page-status').textContent = 'Chargement de vos Pokémon…';
    try {
        const loaded = await OAPI.request(await OAPI.route('trainer_card_options', { uuid: id }));
        // Another account was selected meanwhile.
        if (uuid !== id) return;
        options = loaded;
    } catch (error) {
        if (uuid !== id || sessionExpired(error)) return;
        byId('page-status').textContent = error.status === 404 ? 'Ce compte n’a pas encore de données Cobblemon.' : error.message;
        return;
    }
    choice = { party: options.choice.party ?? null, stats: options.choice.stats ?? [], color: options.choice.color ?? '' };
    byId('trainer-name').textContent = options.name;
    byId('trainer-number').textContent = 'N° ' + options.number;
    byId('trainer-skin').hidden = !options.skin;
    if (options.skin) byId('trainer-skin').src = options.skin;
    byId('save-status').textContent = '';
    showLastCard(options.card);
    buildChoices();
    filterPokemon();
    draw();
    byId('page-status').textContent = '';
    byId('editor').hidden = false;
}
async function save() {
    const id = uuid;
    const status = byId('save-status');
    byId('save').disabled = true;
    status.textContent = 'Génération en cours…';
    try {
        const card = await OAPI.request(await OAPI.route('create_trainer_card', { uuid: id }), 'POST', choice);
        globalThis.updateTrainerCard?.(id, card);
        if (uuid !== id) return;
        showLastCard(card);
        status.textContent = 'Votre carte est à jour.';
    } catch (error) {
        if (uuid === id && !sessionExpired(error)) status.textContent = error.status === 400 ? 'Vos Pokémon ont changé en jeu. Rechargez la page puis réessayez.' : error.message;
    } finally { byId('save').disabled = false; }
}
// Account named by the address (/#dresseur/<uuid>), as linked from the « Mes cartes » tab.
const askedAccount = () => decodeURIComponent(location.hash.split('/')[1] ?? '');
let accounts = [];
let admin = false;
function addAccount(account) {
    const option = element('option', '', account.playername);
    option.value = account.uuid;
    byId('account').append(option);
}
function selectAccount(id) {
    // An administrator can open the card of any player.
    if (admin && id && !accounts.some(account => account.uuid === id)) {
        const account = { uuid: id, playername: id };
        accounts = [...accounts, account];
        addAccount(account);
    }
    const known = accounts.find(account => account.uuid === id) ?? accounts.find(account => account.uuid === uuid) ?? accounts[0];
    byId('account-choice').hidden = accounts.length < 2;
    if (!known || known.uuid === uuid) return;
    byId('account').value = known.uuid;
    return openAccount(known.uuid);
}
async function openTrainer(isAdmin) {
    admin = isAdmin;
    byId('page-status').textContent = 'Chargement de vos Pokémon…';
    try { accounts = await OAPI.request(await OAPI.route('my_accounts')); }
    catch (error) {
        if (!sessionExpired(error)) byId('page-status').textContent = error.message;
        return;
    }
    accounts.forEach(addAccount);
    byId('account').addEventListener('change', () => openAccount(byId('account').value));
    addEventListener('hashchange', () => { if (askedAccount()) selectAccount(askedAccount()); });
    if (!accounts.length && !(admin && askedAccount())) byId('page-status').textContent = 'Aucun compte Minecraft n’est lié à votre compte Discord.';
    await selectAccount(askedAccount());
}
byId('search').addEventListener('input', filterPokemon);
for (const id of ['show', 'sort']) byId(id).addEventListener('change', filterPokemon);
byId('game-party').addEventListener('click', () => { choice.party = null; changed(); });
byId('save').addEventListener('click', save);
globalThis.openTrainer = openTrainer;
// Called by the « Mes cartes » tab after it refreshed the card.
globalThis.updateLastTrainerCard = (id, card) => { if (id === uuid) showLastCard(card); };
})();
