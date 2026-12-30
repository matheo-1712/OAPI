'use strict';
// Home page of a connected member: summary of their Discord profile.
// Which of the two homes is visible depends on data-member on <html> (see session.js).
const node = id => document.getElementById(id);
const DAYS = 30;
// More than 24 hours of voice in a day is a recording error: shown as such, never as a normal day.
const impossible = (field, value) => field === 'vocal_hours' && value > 24;
const count = new Intl.NumberFormat('fr-FR');
const hours = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 });
const dayName = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', month: 'long', timeZone: 'UTC' });
const fullDay = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeZone: 'UTC' });
const first = text => text.replace(/^1 /, '1er ');
const shortDate = date => first(dayName.format(date));
const longDate = date => first(fullDay.format(date));
const messages = value => count.format(value) + (Math.abs(value) < 2 ? ' message' : ' messages');
const voice = value => hours.format(value) + ' h en vocal';

// Days without activity are absent from the API: they are added here with zeros.
function lastDays(daily, end, length = DAYS) {
    const known = new Map(daily.map(day => [day.date.slice(0, 10), day]));
    const last = Date.parse(end.slice(0, 10) + 'T00:00:00Z');
    return Array.from({ length }, (_, index) => {
        const date = new Date(last - (length - 1 - index) * 86400000);
        const day = known.get(date.toISOString().slice(0, 10));
        return { date, message_count: day?.message_count ?? 0, vocal_hours: day?.vocal_hours ?? 0 };
    });
}
// Smallest round number (1, 2, 5, 10, 20…) at or above the highest value.
function scaleTop(highest) {
    if (highest <= 1) return 1;
    const power = 10 ** Math.floor(Math.log10(highest));
    return [1, 2, 5, 10].map(step => step * power).find(step => step >= highest);
}
function element(tag, className, text) {
    const item = document.createElement(tag);
    if (className) item.className = className;
    if (text !== undefined) item.textContent = text;
    return item;
}
function drawChart(name, days, field, format) {
    const total = days.reduce((sum, day) => sum + day[field], 0);
    const top = scaleTop(Math.max(0, ...days.map(day => day[field]).filter(value => !impossible(field, value))));
    const readout = node(name + '-readout');
    const summary = format(total) + ' en ' + days.length + ' jours';
    readout.textContent = summary;
    node(name + '-top').textContent = count.format(top);
    node(name + '-start').textContent = shortDate(days[0].date);
    node(name + '-end').textContent = shortDate(days.at(-1).date);
    const plot = node(name + '-plot');
    plot.replaceChildren(...days.map(day => {
        const slot = element('div', 'chart-slot');
        const bar = element('div', 'chart-bar');
        bar.style.height = Math.min(day[field] / top, 1) * 100 + '%';
        const suffix = impossible(field, day[field]) ? ' (date incorrecte)' : '';
        slot.append(bar);
        slot.addEventListener('pointerenter', () => { readout.textContent = shortDate(day.date) + ' : ' + format(day[field]) + suffix; });
        return slot;
    }));
    plot.onpointerleave = () => { readout.textContent = summary; };
}
function drawProfile(activity) {
    if (!Number.isFinite(activity.total_messages) || !Number.isFinite(activity.total_vocal_hours) || !Array.isArray(activity.daily)) throw new Error('Réponse d’activité invalide.');
    node('total-messages').textContent = count.format(activity.total_messages);
    node('total-voice').textContent = hours.format(activity.total_vocal_hours) + ' h';
    for (const [id, channel] of [['text-channel', activity.favorite_text_channel], ['voice-channel', activity.favorite_voice_channel]]) {
        node(id).textContent = node(id).title = channel?.name || 'Aucun';
    }

    const days = lastDays(activity.daily, activity.fetched_at);
    drawChart('messages', days, 'message_count', messages);
    drawChart('voice', days, 'vocal_hours', voice);
    node('days-table').replaceChildren(...[...days].reverse().map(day => {
        const row = element('tr');
        row.append(element('td', '', shortDate(day.date)), element('td', '', count.format(day.message_count)), element('td', '', hours.format(day.vocal_hours)));
        return row;
    }));

    const { record_messages_day: written, record_vocal_day: spoken, top_voice_companion: companion } = activity;
    const records = [
        written && ['Plus grosse journée en messages', messages(written.message_count) + ', le ' + longDate(new Date(written.date.slice(0, 10)))],
        spoken && ['Plus longue journée en vocal', hours.format(spoken.vocal_hours) + ' h, le ' + longDate(new Date(spoken.date.slice(0, 10)))],
        companion && ['Le plus souvent en vocal avec', companion.username + ', ' + count.format(companion.records_together) + (companion.records_together < 2 ? ' jour' : ' jours')]
    ].filter(Boolean);
    node('records').replaceChildren(...records.map(([label, value]) => {
        const row = element('div');
        row.append(element('dt', '', label), element('dd', '', value));
        return row;
    }));
    node('records-section').hidden = !records.length;
    node('profile-note').textContent = [
        activity.daily_complete === false && 'Une partie de l’activité n’a pas de date : elle compte dans les totaux, mais pas dans les jours ni les records.',
        activity.daily.some(day => day.date < activity.records_since) && 'Les records de journée partent du ' + longDate(new Date(activity.records_since)) + ' : les dates plus anciennes ont été importées et ne sont pas fiables.',
        activity.daily.some(day => !(day.date < activity.records_since) && impossible('vocal_hours', day.vocal_hours)) && 'Certains jours dépassent 24 h de vocal à cause d’une erreur d’enregistrement : ils comptent dans les totaux, pas dans les records.',
        activity.channel_counters_complete === false && 'Les salons favoris reposent sur des compteurs incomplets.'
    ].filter(Boolean).join(' ');
}
// Tabs follow the address (/#cartes), so they can be linked to and work with « back ».
let member = null;
const openers = {
    cartes: () => openCards(member.role === 'Admin'),
    dresseur: () => openTrainer(member.role === 'Admin')
};
const opened = new Set();
function showTab() {
    const links = [...node('tabs').children];
    // The part after « / » belongs to the tab: /#dresseur/<uuid>.
    const wanted = location.hash.slice(1).split('/')[0];
    const current = links.some(link => link.dataset.tab === wanted) ? wanted : links[0].dataset.tab;
    for (const link of links) {
        if (link.dataset.tab === current) link.setAttribute('aria-current', 'page');
        else link.removeAttribute('aria-current');
    }
    for (const panel of document.querySelectorAll('.tab-panel')) panel.hidden = panel.dataset.tab !== current;
    // What a tab needs is requested once, the first time a member opens it.
    if (member && openers[current] && !opened.has(current)) {
        opened.add(current);
        openers[current]();
    }
}
async function loadProfile() {
    const status = node('profile-status');
    node('profile-retry').hidden = true;
    status.textContent = 'Chargement de votre activité…';
    try {
        drawProfile(await OAPI.request(await OAPI.route('personal')));
        node('profile').hidden = false;
        status.textContent = '';
    } catch (error) {
        if (error.status === 401) return globalThis.showSession?.({ authenticated: false });
        status.textContent = error.message;
        node('profile-retry').hidden = false;
    }
}
async function loadHome() {
    let session;
    try { session = await OAPI.request('/api/auth/me'); }
    catch (error) {
        node('profile-status').textContent = 'Connexion indisponible. ' + error.message;
        return;
    }
    globalThis.showSession?.(session);
    if (!session.authenticated) return;
    member = session;
    showTab();
    node('profile-name').textContent = session.username;
    node('profile-role').textContent = { Admin: 'Admin', LoutreInvesti: 'Loutre investie' }[session.role] || 'Membre';
    if (session.avatar_url) {
        const avatar = node('profile-avatar');
        avatar.addEventListener('load', () => { avatar.hidden = false; });
        avatar.src = session.avatar_url;
    }
    await loadProfile();
}
node('profile-retry').addEventListener('click', loadProfile);
addEventListener('hashchange', showTab);
showTab();
loadHome();
