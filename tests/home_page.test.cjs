const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const activity = {
    total_messages: 1234, total_vocal_hours: 10.5, daily_complete: true, channel_counters_complete: true,
    favorite_text_channel: { name: 'général' }, favorite_voice_channel: null, fetched_at: '2026-03-02T23:30:00Z',
    record_messages_day: { date: '2026-03-01', message_count: 40, vocal_hours: 0 }, record_vocal_day: null,
    top_voice_companion: { id: '1', username: '<b>Castor</b>', records_together: 1 },
    daily: [{ date: '2026-01-01', message_count: 900, vocal_hours: 9 }, { date: '2026-03-01', message_count: 40, vocal_hours: 1.5 }]
};
function home(session, answer, hash = '') {
    const nodes = new Map(), requests = [], sessions = [], events = {}, accounts = [], trainers = [];
    const tab = name => ({ dataset:{ tab:name }, hidden:false, current:false, setAttribute() { this.current=true; }, removeAttribute() { this.current=false; } });
    const links = ['activite','cartes','dresseur'].map(tab), panels = ['activite','cartes','dresseur'].map(tab), location = { hash };
    const element = () => ({ hidden:false, textContent:'', style:{}, children:[], events:{}, addEventListener(name, fn) { this.events[name]=fn; }, append(...items) { this.children.push(...items); }, replaceChildren(...items) { this.children=items; } });
    const get = id => { if (!nodes.has(id)) nodes.set(id, element()); return nodes.get(id); };
    get('profile').hidden = true;
    get('tabs').children = links;
    const context = vm.createContext({ document:{ getElementById:get, createElement:element, querySelectorAll:() => panels }, Intl, location,
        addEventListener: (name, fn) => { events[name]=fn; }, openCards: admin => accounts.push(admin), openTrainer: admin => trainers.push(admin), showSession: value => sessions.push(value),
        OAPI:{ route: async name => '/' + name, request: async path => { requests.push(path); if (path === '/api/auth/me') return session; if (answer.error) throw answer.error; return answer; } } });
    vm.runInContext(fs.readFileSync('public/home.js','utf8'), context);
    return { get, requests, sessions, context, links, panels, location, events, accounts, trainers };
}
const settle = () => new Promise(resolve => setImmediate(resolve));
test('visitors never trigger a profile request', async () => {
    const page = home({ authenticated:false }, activity);
    await settle();
    assert.deepEqual(page.requests, ['/api/auth/me']);
    assert.equal(page.get('profile').hidden, true);
});
test('a member sees their profile, with missing days drawn as zeros', async () => {
    const page = home({ authenticated:true, username:'Loutre', role:'Normal', avatar_url:null }, activity);
    await settle();
    assert.equal(page.get('profile-name').textContent, 'Loutre');
    assert.equal(page.get('profile').hidden, false);
    assert.equal(page.get('voice-channel').textContent, 'Aucun');
    const slots = page.get('messages-plot').children;
    assert.equal(slots.length, 30);
    assert.equal(page.get('messages-readout').textContent, '40 messages en 30 jours');
    assert.equal(slots[28].children[0].style.height, '80%');
    assert.equal(slots[29].children[0].style.height, '0%');
    slots[28].events.pointerenter();
    assert.equal(page.get('messages-readout').textContent, '1er mars : 40 messages');
    assert.equal(page.get('days-table').children.length, 30);
    const records = page.get('records').children.map(row => row.children[1].textContent);
    assert.deepEqual(records, ['40 messages, le 1er mars 2026', '<b>Castor</b>, 1 jour']);
});
test('a day above 24 hours of voice is flagged and does not flatten the chart', async () => {
    const page = home({ authenticated:true, username:'Loutre' }, { ...activity, daily: [{ date:'2026-03-01', message_count:1, vocal_hours:76.3 }, { date:'2026-03-02', message_count:1, vocal_hours:5 }] });
    await settle();
    const slots = page.get('voice-plot').children;
    assert.equal(slots[28].children[0].style.height, '100%');
    assert.equal(slots[29].children[0].style.height, '100%');
    slots[28].events.pointerenter();
    assert.match(page.get('voice-readout').textContent, /76,3 h en vocal \(date incorrecte\)/);
    assert.match(page.get('profile-note').textContent, /dépassent 24 h/);
});
test('the start of day records is explained only when older days exist', async () => {
    const day = { date:'2026-05-01', message_count:1, vocal_hours:76.3 };
    const imported = home({ authenticated:true, username:'Loutre' }, { ...activity, records_since:'2026-05-24', daily:[day] });
    await settle();
    assert.match(imported.get('profile-note').textContent, /partent du 24 mai 2026/);
    assert.doesNotMatch(imported.get('profile-note').textContent, /dépassent 24 h/);
    const recent = home({ authenticated:true, username:'Loutre' }, { ...activity, records_since:'2026-05-24', daily:[{ ...day, date:'2026-06-01', vocal_hours:2 }] });
    await settle();
    assert.equal(recent.get('profile-note').textContent, '');
});
test('tabs follow the address and load their content once, for members only', async () => {
    const page = home({ authenticated:true, username:'Loutre', role:'Admin' }, activity);
    await settle();
    assert.deepEqual(page.panels.map(panel => panel.hidden), [false, true, true]);
    assert.deepEqual(page.accounts, []);
    for (const hash of ['#cartes', '#activite', '#cartes']) { page.location.hash = hash; page.events.hashchange(); }
    assert.deepEqual(page.panels.map(panel => panel.hidden), [true, false, true]);
    assert.deepEqual(page.links.map(link => link.current), [false, true, false]);
    assert.deepEqual(page.accounts, [true]);
    for (const hash of ['#dresseur/u1', '#activite', '#dresseur']) { page.location.hash = hash; page.events.hashchange(); }
    assert.deepEqual(page.trainers, [true]);
    page.location.hash = '#inconnu'; page.events.hashchange();
    assert.deepEqual(page.panels.map(panel => panel.hidden), [false, true, true]);
    const linked = home({ authenticated:true, username:'Loutre' }, activity, '#cartes');
    await settle();
    assert.deepEqual(linked.accounts, [false]);
    const visitor = home({ authenticated:false }, activity, '#cartes');
    await settle();
    assert.deepEqual(visitor.accounts, []);
});
test('a failed profile can be retried and an expired session returns to the visitor page', async () => {
    const failed = home({ authenticated:true, username:'Loutre' }, { error: Object.assign(new Error('Service indisponible'), { status:503 }) });
    await settle();
    assert.equal(failed.get('profile-status').textContent, 'Service indisponible');
    assert.equal(failed.get('profile-retry').hidden, false);
    const expired = home({ authenticated:true, username:'Loutre' }, { error: Object.assign(new Error('expirée'), { status:401 }) });
    await settle();
    assert.equal(expired.sessions.at(-1).authenticated, false);
});
