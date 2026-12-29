"use strict";
(() => {
    const button = (id) => document.getElementById(id);
    const create = button('newBook'), open = button('openBook');
    const error = document.getElementById('startError');
    const invoke = window.__TAURI__.core.invoke;
    function failed(reason) {
        error.textContent = String(reason);
        error.hidden = false;
    }
    async function choose(source) {
        if (source.disabled)
            return;
        create.disabled = open.disabled = true;
        error.hidden = true;
        try {
            const ready = await invoke('choose_notebook', { create: source === create });
            if (ready) {
                window.location.replace('index.html');
                return;
            }
        }
        catch (reason) {
            failed(reason);
        }
        create.disabled = open.disabled = false;
        source.focus();
    }
    for (const action of [create, open])
        action.onclick = () => void choose(action);
    document.addEventListener('keydown', event => {
        if (event.isComposing || (!event.ctrlKey && !event.metaKey))
            return;
        const key = event.key.toLowerCase();
        if (key !== 'n' && key !== 'o')
            return;
        event.preventDefault();
        if (!event.repeat)
            void choose(key === 'n' ? create : open);
    });
})();
