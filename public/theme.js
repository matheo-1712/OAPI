'use strict';
// Loaded in <head> without defer: the saved theme applies before the first paint.
(() => {
    const themes = {
        mateloutre: { label: 'Mateloutre', icon: '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5Z"/>' },
        moustillon: { label: 'Moustillon', icon: '<circle cx="12" cy="12" r="4"/><path d="M12 3v1.5M12 19.5V21M3 12h1.5M19.5 12H21M5.6 5.6l1.1 1.1M17.3 17.3l1.1 1.1M5.6 18.4l1.1-1.1M17.3 6.7l1.1-1.1"/>' }
    };
    const names = Object.keys(themes);
    const root = document.documentElement;
    const read = key => { try { return localStorage.getItem(key); } catch (_) { return null; } };
    const save = name => { try { localStorage.setItem('theme', name); } catch (_) { /* The theme still applies to this page. */ } };
    root.toggleAttribute('data-member', read('member') === '1');
    const saved = read('theme');
    root.dataset.theme = names.includes(saved) ? saved : names[0];

    document.addEventListener('DOMContentLoaded', () => {
        const toggle = document.createElement('button');
        toggle.type = 'button';
        toggle.className = 'theme-toggle';
        const next = () => names[(names.indexOf(root.dataset.theme) + 1) % names.length];
        const describe = () => {
            const theme = themes[next()];
            toggle.title = 'Passer au thème ' + theme.label;
            toggle.setAttribute('aria-label', toggle.title);
            toggle.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true">' + theme.icon + '</svg>';
        };
        toggle.addEventListener('click', () => {
            root.dataset.theme = next();
            save(root.dataset.theme);
            describe();
        });
        describe();
        document.body.append(toggle);
    });
})();
