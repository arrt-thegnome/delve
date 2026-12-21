// What every page shares: the API, browser storage (in try/catch: it can be
// missing or refused), the marks a page carries, and dictation-safe boxes.
'use strict';

const Delve = (() => {
  const store = {
    get(key) {
      try { return localStorage.getItem(key); } catch (e) { return null; }
    },
    set(key, value) {
      try {
        if (value === null || value === undefined || value === '') localStorage.removeItem(key);
        else localStorage.setItem(key, value);
      } catch (e) { /* no storage: the draft lives only in the box */ }
    },
  };

  // An element: el('a', { href: '/' }, 'text', child).
  function el(tag, attrs, ...kids) {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs || {})) {
      if (value === null || value === undefined || value === false) continue;
      if (key === 'class') node.className = value;
      else if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
      else node.setAttribute(key, value === true ? '' : value);
    }
    for (const kid of kids) {
      if (kid === null || kid === undefined || kid === false) continue;
      node.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
    }
    return node;
  }

  // The session is gone (reset): show the "not paired" page.
  function unpaired(status) {
    if (status === 403) location.reload();
  }

  async function get(path) {
    const answer = await fetch(path, { credentials: 'same-origin', headers: { Accept: 'application/json' } });
    unpaired(answer.status);
    const body = await answer.json().catch(() => ({}));
    return { status: answer.status, body };
  }

  async function post(path, body) {
    const answer = await fetch(path, {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
    unpaired(answer.status);
    const reply = await answer.json().catch(() => ({ refused: 'The server sent something unreadable' }));
    return { status: answer.status, body: reply };
  }

  // A label's class: its word's colour; an agent's is marked as one.
  function labelClass(label) {
    if (label.startsWith('agent says')) return 'label agent';
    return 'label ' + label.toLowerCase();
  }

  // KIND · LABEL · from an agent, each in words.
  function marks(item) {
    return el('span', { class: 'marks' },
      el('span', { class: 'kind' }, item.kind),
      item.label ? el('span', { class: labelClass(item.label) }, item.label) : null,
      item.from_agent ? el('span', { class: 'agent' }, item.from_agent) : null);
  }

  // A page in a list: a tappable row to read it.
  function row(item) {
    return el('li', {},
      el('a', { class: 'row', href: '/page/' + encodeURIComponent(item.id) },
        el('span', { class: 'title' }, item.title),
        marks(item)));
  }

  // Calls `changed` as the text changes, but never in the middle of an IME
  // composition (dictation): once more when it ends.
  function onText(box, changed) {
    let composing = false;
    box.addEventListener('compositionstart', () => { composing = true; });
    box.addEventListener('compositionend', () => { composing = false; changed(); });
    box.addEventListener('input', (e) => { if (!composing && !e.isComposing) changed(); });
    return () => composing;
  }

  function say(node, text, kind) {
    node.className = 'said' + (kind ? ' ' + kind : '');
    node.textContent = text;
  }

  return { store, el, get, post, marks, row, onText, say };
})();

// The installable app's worker (sw.js): only on HTTPS, where Chrome offers
// it; the tunnel's plain-HTTP address has no `serviceWorker` and skips it.
if ('serviceWorker' in navigator) {
  navigator.serviceWorker.register('/sw.js').catch(() => { /* the pages work without it */ });
}
