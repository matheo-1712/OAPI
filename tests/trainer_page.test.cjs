const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const pokemon = (id, name, extra = {}) => ({ id, name, species: name, level: 50, gender: 'MALE', is_shiny: false, party_slot: null, sprites: ['https://sprites.example/' + id + '.png'], ...extra });
const answer = (extra = {}) => ({
    name: 'Loutre', number: '00042', skin: null, max_stats: 2, card: null,
    stats: ['pokedex', 'captures', 'world'].map(key => ({ key, label: key, value: '<b>' + key + '</b>' })),
    colors: ['mateloutre', 'nuit'].map(key => ({ key, label: key, background: '#111111', slot: '#222222', panel: '#333333', mark: '#444444' })),
    pokemon: [pokemon('a', 'Patrasche', { species: 'Charizard', party_slot: 1 }), ...['b', 'c', 'd', 'e', 'f'].map((id, index) => pokemon(id, id, { party_slot: index + 2 })),
        pokemon('g', 'Évoli', { is_shiny: true, level: 90 })],
    choice: { party: null, stats: ['pokedex'], color: 'mateloutre' }, ...extra
});
function page({ admin = false, accounts = [{ uuid: 'u1', playername: 'Loutre' }], options = answer(), failure = null, hash = '' } = {}) {
    const nodes = new Map(), requests = [], sessions = [], events = {}, updates = [], location = { hash, origin: 'https://oapi.example' };
    const element = tag => ({
        tag, hidden: false, disabled: false, checked: false, textContent: '', value: '', children: [], events: {}, dataset: {}, attributes: {},
        style: { setProperty() {} }, addEventListener(name, fn) { this.events[name] = fn; }, setAttribute(name, value) { this.attributes[name] = value; },
        append(...items) { this.children.push(...items); }, replaceChildren(...items) { this.children = items; }, replaceWith(item) { this.replacement = item; },
        querySelectorAll() { return this.children.flatMap(child => child.children.filter(item => item.tag === 'input')); }
    });
    const get = id => { if (!nodes.has(id)) nodes.set(id, element('div')); return nodes.get(id); };
    get('show').value = 'all'; get('sort').value = 'box';
    const context = vm.createContext({
        document: { getElementById: get, createElement: element, createElementNS: (_, tag) => element(tag) }, Intl, location,
        addEventListener: (name, fn) => { events[name] = fn; }, showSession: value => sessions.push(value), updateTrainerCard: (uuid, card) => updates.push([uuid, card.url]),
        OAPI: {
            route: async (name, params) => '/' + name + (params ? '/' + params.uuid : ''), imageURL: value => 'https://oapi.example' + value,
            request: async (path, method = 'GET', body) => {
                requests.push({ path, method, body: body && JSON.parse(JSON.stringify(body)) });
                if (path === '/my_accounts') return accounts;
                if (failure) throw failure;
                return method === 'POST' ? { url: '/generated_images/a.png', generated_at: '2026-12-30T10:00:00Z' } : options;
            }
        }
    });
    vm.runInContext(fs.readFileSync('public/dresseur.js', 'utf8'), context);
    context.openTrainer(admin);
    const names = () => get('pokemon').children.map(tile => tile.children[1].textContent);
    const click = name => get('pokemon').children.find(tile => tile.children[1].textContent === name).events.click();
    return { get, requests, sessions, names, click, events, location, updates };
}
const settle = () => new Promise(resolve => setImmediate(resolve));

test('nothing is requested until the tab is opened', () => {
    const context = vm.createContext({ document: { getElementById: () => ({ addEventListener() {} }) }, Intl, OAPI: null });
    vm.runInContext(fs.readFileSync('public/dresseur.js', 'utf8'), context);
    assert.equal(typeof context.openTrainer, 'function');
});
test('the card follows the party in game until a Pokémon is changed', async () => {
    const view = page();
    await settle();
    assert.equal(view.get('editor').hidden, false);
    await view.get('save').events.click();
    assert.deepEqual(view.requests.at(-1), { path: '/create_trainer_card/u1', method: 'POST', body: { party: null, stats: ['pokedex'], color: 'mateloutre' } });
    assert.match(view.get('last-date').textContent, /30 décembre 2026/);
    // The « Mes cartes » tab shows the same card.
    assert.deepEqual(view.updates, [['u1', '/generated_images/a.png']]);

    view.click('Évoli');
    assert.match(view.get('pokemon-status').textContent, /six places sont prises/);
    // Clicking a Pokémon of the preview frees its place, which the next one takes.
    view.get('trainer-party').children[1].events.click();
    assert.equal(view.get('pokemon-status').textContent, '5 sur 6');
    view.click('Évoli');
    await view.get('save').events.click();
    assert.deepEqual(view.requests.at(-1).body.party, ['a', 'g', 'c', 'd', 'e', 'f']);
    view.get('game-party').events.click();
    await view.get('save').events.click();
    assert.equal(view.requests.at(-1).body.party, null);
});
test('statistics keep the order in which they are ticked, up to the limit', async () => {
    const view = page();
    await settle();
    const input = key => view.get('stats').querySelectorAll().find(item => item.value === key);
    input('world').events.change();
    assert.equal(input('captures').disabled, true);
    input('pokedex').events.change();
    input('captures').events.change();
    await view.get('save').events.click();
    assert.deepEqual(view.requests.at(-1).body.stats, ['world', 'captures']);
    // Values are written as text, never as HTML.
    assert.equal(view.get('trainer-stats').children[0].children[1].textContent, '<b>world</b>');
});
test('Pokémon are found by nickname or species, without accents', async () => {
    const view = page();
    await settle();
    const search = text => { view.get('search').value = text; view.get('search').events.input(); return view.names(); };
    assert.deepEqual(search('evoli'), ['Évoli']);
    assert.deepEqual(search('chariz'), ['Patrasche']);
    assert.deepEqual(search('zzz'), []);
    assert.equal(view.get('no-pokemon').hidden, false);
    search('');
    view.get('show').value = 'shiny'; view.get('show').events.change();
    assert.deepEqual(view.names(), ['Évoli']);
});
test('a missing sprite becomes a Poké Ball', async () => {
    const view = page();
    await settle();
    const image = view.get('pokemon').children[0].children[0];
    assert.equal(image.tag, 'img');
    image.events.error();
    assert.equal(image.replacement.tag, 'svg');
});
test('accounts without data, expired sessions and foreign accounts are handled', async () => {
    const none = page({ failure: Object.assign(new Error('HTTP 404'), { status: 404 }) });
    await settle();
    assert.match(none.get('page-status').textContent, /données Cobblemon/);
    const expired = page({ failure: Object.assign(new Error('Session'), { status: 401 }) });
    await settle();
    assert.equal(expired.sessions.at(-1).authenticated, false);
    const member = page({ hash: '#dresseur/other' });
    await settle();
    assert.equal(member.requests.at(-1).path, '/trainer_card_options/u1');
    const admin = page({ hash: '#dresseur/other', admin: true });
    await settle();
    assert.equal(admin.requests.at(-1).path, '/trainer_card_options/other');
});
test('the address chooses the account, even once the tab is open', async () => {
    const view = page({ accounts: [{ uuid: 'u1', playername: 'Loutre' }, { uuid: 'u2', playername: 'Petite' }], hash: '#dresseur/u2' });
    await settle();
    assert.equal(view.requests.at(-1).path, '/trainer_card_options/u2');
    assert.equal(view.get('account').value, 'u2');
    const change = hash => { view.location.hash = hash; view.events.hashchange(); };
    change('#cartes'); change('#dresseur');
    await settle();
    assert.equal(view.requests.length, 2);
    change('#dresseur/u1');
    await settle();
    assert.equal(view.requests.at(-1).path, '/trainer_card_options/u1');
});
