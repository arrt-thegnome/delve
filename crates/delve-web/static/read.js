// Read: a page's marks, title and text, then its parents, children and
// jumps as lists to tap through.
'use strict';

(() => {
  const root = document.getElementById('page');
  const el = Delve.el;
  const id = decodeURIComponent(location.pathname.replace(/^\/page\//, ''));

  // The text: plain, its page mentions and web addresses tappable.
  function text(pieces) {
    const box = el('div', { class: 'text' });
    for (const piece of pieces) {
      if (piece.page) box.append(el('a', { href: '/page/' + encodeURIComponent(piece.page) }, piece.text));
      else if (piece.url) box.append(el('a', { href: piece.url, rel: 'noopener noreferrer', target: '_blank' }, piece.text));
      else box.append(piece.text);
    }
    return box;
  }

  function section(name, items) {
    return [
      el('h2', {}, name, ' ', el('span', { class: 'count' }, '· ' + items.length)),
      items.length ? el('ul', { class: 'rows' }, ...items.map(Delve.row)) : el('p', { class: 'empty' }, 'None'),
    ];
  }

  async function open() {
    let answer;
    try {
      answer = await Delve.get('/api/page?id=' + encodeURIComponent(id));
    } catch (e) {
      root.replaceChildren(el('p', { class: 'said alarm' }, "Couldn't reach Delve, or its sign-in ran out: reload the page."));
      return;
    }
    if (answer.status !== 200) {
      root.replaceChildren(el('h1', {}, 'Not here'), el('p', { class: 'said' }, answer.body.refused || "This page couldn't be opened."));
      return;
    }
    const page = answer.body;
    document.title = page.title + ' · Delve';
    const hasText = page.body.some((p) => p.text.trim());
    const capture = '/capture?parent=' + encodeURIComponent(page.id) + '&title=' + encodeURIComponent(page.title);
    root.replaceChildren(
      Delve.marks(page),
      el('h1', {}, page.title),
      hasText ? text(page.body) : el('p', { class: 'empty' }, 'No text yet.'),
      el('p', { class: 'actions' }, el('a', { class: 'button', href: capture }, 'Capture here')),
      ...section('Parents', page.parents),
      ...section('Children', page.children),
      ...section('Jumps', page.jumps),
    );
  }

  open();
})();
