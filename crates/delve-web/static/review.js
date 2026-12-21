// Review: what agents left waiting, with Ctrl+R's rules and words. Keep
// and Put back act on a page; Confirm on one agent's label. Merges wait for
// the desktop.
'use strict';

(() => {
  const el = Delve.el;
  const list = document.getElementById('list');
  const count = document.getElementById('count');
  const said = document.getElementById('said');
  let busy = false;

  async function act(path, body, where) {
    if (busy) return;
    busy = true;
    for (const b of list.querySelectorAll('button')) b.disabled = true;
    let answer;
    try {
      answer = await Delve.post(path, body);
    } catch (e) {
      busy = false;
      Delve.say(said, "Couldn't reach Delve, or its sign-in ran out: reload the page. Nothing changed.", 'alarm');
      for (const b of list.querySelectorAll('button')) b.disabled = false;
      return;
    }
    busy = false;
    const reply = answer.body;
    if (answer.status === 409 && reply.page) {
      location.href = reply.page;
      return;
    }
    if (answer.status === 200 && reply.ok) {
      Delve.say(said, reply.what + '.', 'ok');
      await load();
      return;
    }
    for (const b of list.querySelectorAll('button')) b.disabled = false;
    // The window's reason, beside what was tapped.
    const why = el('p', { class: 'said alarm', role: 'alert' }, reply.refused || "Couldn't do that.");
    where.after(why);
    Delve.say(said, '');
  }

  function card(page) {
    // Keep and Put back are for a page an agent made; a page of the user with
    // an agent's label on a link has only that label to confirm.
    const buttons = page.from_agent ? el('p', { class: 'actions' },
      el('button', { type: 'button', class: 'primary', onclick: (e) => act('/api/keep', { id: page.id }, e.target.parentNode) }, 'Keep'),
      el('button', { type: 'button', onclick: (e) => act('/api/put-back', { id: page.id }, e.target.parentNode) }, 'Put back')) : null;
    const labels = page.labels.map((row) => {
      const line = el('div', { class: 'labelrow' },
        el('span', { class: 'what' }, row.other ? row.row : 'Its label', ' ', el('span', { class: 'label agent' }, row.words)),
        el('button', { type: 'button', onclick: () => act('/api/confirm', { id: page.id, other: row.other }, line) }, 'Confirm'));
      return line;
    });
    return el('section', { class: 'card' },
      el('a', { class: 'title', href: '/page/' + encodeURIComponent(page.id) }, page.title),
      Delve.marks(page),
      buttons,
      ...labels);
  }

  async function load() {
    let answer;
    try {
      answer = await Delve.get('/api/review');
    } catch (e) {
      Delve.say(said, "Couldn't reach Delve, or its sign-in ran out: reload the page.", 'alarm');
      return;
    }
    const review = answer.body;
    count.textContent = review.count + (review.merges ? ' · ' + review.merges + ' MERGE' + (review.merges === 1 ? '' : 'S') + ' WAIT FOR THE DESKTOP' : '');
    const pages = review.pages || [];
    // Ctrl+R's groups, each headed with its words and how many pages wait
    // in it: FALSE, weak read, DISPUTED, the rest.
    const counts = new Map((review.groups || []).map((g) => [g.heading, g.count]));
    const shown = [];
    pages.forEach((page, i) => {
      if (page.group && (i === 0 || pages[i - 1].group !== page.group)) {
        shown.push(el('h3', { class: 'group' }, page.group + ' · ' + (counts.get(page.group) || 0)));
      }
      shown.push(card(page));
    });
    list.replaceChildren(...(pages.length ? shown : [el('p', { class: 'empty' }, 'Nothing waits for review.')]));
  }

  load();
})();
