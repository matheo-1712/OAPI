'use strict';
// Shared by every page: account area of the header and preloading of the monitoring page.
// Pages that already read the session call showSession() themselves; the others load this
// script with data-load.
// The last known state is kept so theme.js can show the right home page before the first paint.
function rememberMember(connected) {
    document.documentElement.toggleAttribute('data-member', connected);
    try { connected ? localStorage.setItem('member', '1') : localStorage.removeItem('member'); } catch (_) { /* The page still updates once loaded. */ }
}
function showSession(session) {
    const link = document.getElementById('account-link');
    const name = document.getElementById('account-name');
    if (!link || !name) return;
    const connected = Boolean(session.authenticated);
    name.textContent = connected ? session.username : '';
    name.hidden = !connected;
    link.textContent = connected ? 'Déconnexion' : 'Connexion';
    rememberMember(connected);
    link.onclick = () => rememberMember(false);
    link.href = '/api/auth/' + (connected ? 'logout' : 'login') + '?return_to=' + encodeURIComponent(location.pathname);
}
// Last service states, kept for the tab so the monitoring page opens already filled.
const monitoringCache = {
    read() {
        try {
            const cached = JSON.parse(sessionStorage.getItem('monitoring'));
            return cached && Array.isArray(cached.data?.services) && Date.now() - cached.at < 5 * 60000 ? cached : null;
        } catch (_) { return null; }
    },
    write(data) {
        try { sessionStorage.setItem('monitoring', JSON.stringify({ at: Date.now(), data })); } catch (_) { /* The page then loads normally. */ }
    },
    async preload() {
        const cached = this.read();
        if (document.hidden || (cached && Date.now() - cached.at < 30000)) return;
        try {
            const response = await fetch('/api/monitoring', { cache: 'no-store' });
            if (response.ok) this.write(await response.json());
        } catch (_) { /* The monitoring page reports its own errors. */ }
    }
};
(() => {
    const load = 'load' in document.currentScript.dataset;
    const params = new URLSearchParams(location.search);
    if (params.has('login_error')) {
        const notice = document.createElement('p');
        notice.className = 'wrap notice';
        notice.setAttribute('role', 'alert');
        notice.textContent = 'La connexion avec Discord a échoué. Réessayez.';
        document.querySelector('.band').after(notice);
    }
    if (params.has('login') || params.has('login_error')) history.replaceState(null, '', location.pathname + location.hash);
    if (!document.getElementById('status-grid')) {
        monitoringCache.preload();
        setInterval(() => monitoringCache.preload(), 60000);
        document.addEventListener('visibilitychange', () => monitoringCache.preload());
    }
    if (load) {
        fetch('/api/auth/me', { credentials: 'same-origin', cache: 'no-store' })
            .then(response => response.ok ? response.json() : Promise.reject(new Error('Session unavailable')))
            .then(showSession)
            .catch(() => { /* The sign-in link stays usable. */ });
    }
})();
