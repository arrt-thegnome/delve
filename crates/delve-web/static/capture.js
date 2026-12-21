// Capture: one big box for a note, a question or a link, under a parent
// picked by search or the Inbox. Dictation-safe: nothing acts during an IME
// composition (Gboard's voice typing), Enter never sends in the middle of
// one, and the draft is kept in the browser as he talks, so a dropped
// connection or a reload loses nothing.
'use strict';

(() => {
  const el = Delve.el;
  const note = document.getElementById('note');
  const question = document.getElementById('question');
  const saveButton = document.getElementById('save');
  const said = document.getElementById('said');
  const parentName = document.getElementById('parent-name');
  const change = document.getElementById('parent-change');
  const picker = document.getElementById('picker');
  const parentBox = document.getElementById('parent-q');
  const parentList = document.getElementById('parent-results');
  const offer = document.getElementById('offer');
  const offerWords = document.getElementById('offer-words');
  const NOTE = 'delve-web.capture.note';
  const PARENT = 'delve-web.capture.parent';
  const QUESTION = 'delve-web.capture.question';
  let parent = null; // { id, title }, or null for the Inbox
  let existing = null; // the page the server offered to link
  let busy = false;

  // ---- the draft, kept as he talks ----

  function keep() {
    Delve.store.set(NOTE, note.value);
    if (existing) hideOffer(); // the words changed: the offer was for others
  }

  let composing = false;
  note.addEventListener('compositionstart', () => { composing = true; });
  note.addEventListener('compositionend', () => { composing = false; keep(); });
  // Every change, composing or not, is kept: dictation saves as it comes.
  note.addEventListener('input', keep);
  // Enter is a new line (a phone keyboard has no other way to start one);
  // Ctrl+Enter saves from a hardware keyboard, as Save does. Never in the
  // middle of a composition: that Enter is the IME's.
  note.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || !(e.ctrlKey || e.metaKey)) return;
    if (composing || e.isComposing || e.keyCode === 229) return;
    e.preventDefault();
    send();
  });

  question.addEventListener('change', () => Delve.store.set(QUESTION, question.checked ? '1' : ''));

  // ---- the parent ----

  function showParent() {
    parentName.textContent = parent ? parent.title : 'Inbox';
  }

  function setParent(chosen) {
    parent = chosen;
    Delve.store.set(PARENT, chosen ? JSON.stringify(chosen) : '');
    showParent();
    closePicker();
    if (existing) hideOffer();
  }

  function closePicker() {
    picker.hidden = true;
    change.setAttribute('aria-expanded', 'false');
  }

  change.addEventListener('click', () => {
    const open = picker.hidden;
    picker.hidden = !open;
    change.setAttribute('aria-expanded', String(open));
    if (open) {
      parentBox.value = '';
      listParents([]);
      parentBox.focus();
    }
  });

  function listParents(results) {
    const inbox = el('li', {}, el('button', { class: 'row', type: 'button', onclick: () => setParent(null) }, el('span', { class: 'title' }, 'Inbox'), el('span', { class: 'marks' }, 'PHONE INBOX')));
    const rows = results.map((r) => el('li', {}, el('button', { class: 'row', type: 'button', onclick: () => setParent({ id: r.id, title: r.title }) }, el('span', { class: 'title' }, r.title), Delve.marks(r))));
    parentList.replaceChildren(inbox, ...rows);
  }

  let parentTimer = null;
  let parentAsked = 0;
  Delve.onText(parentBox, () => {
    clearTimeout(parentTimer);
    parentTimer = setTimeout(async () => {
      const text = parentBox.value.trim();
      const mine = ++parentAsked;
      if (!text) return listParents([]);
      try {
        const answer = await Delve.get('/api/find?q=' + encodeURIComponent(text));
        if (mine === parentAsked) listParents((answer.body.results || []).slice(0, 8));
      } catch (e) {
        Delve.say(said, "Couldn't reach Delve to find pages, or its sign-in ran out: reload the page.", 'alarm');
      }
    }, 150);
  });

  // ---- saving ----

  function hideOffer() {
    existing = null;
    offer.hidden = true;
  }

  async function send(choice) {
    if (busy) return;
    const text = note.value.trim();
    if (!text) {
      Delve.say(said, 'Say or type something first.', 'alarm');
      return;
    }
    busy = true;
    saveButton.disabled = true;
    Delve.say(said, 'Saving…');
    const body = { text, parent: parent ? parent.id : null, question: question.checked };
    if (choice === 'link') { body.choice = 'link'; body.existing = existing && existing.id; }
    if (choice === 'new') body.choice = 'new';
    let answer;
    try {
      answer = await Delve.post('/api/capture', body);
    } catch (e) {
      Delve.say(said, "Couldn't reach Delve, or its sign-in ran out: reload the page. Your draft is still here.", 'alarm');
      busy = false;
      saveButton.disabled = false;
      return;
    }
    busy = false;
    saveButton.disabled = false;
    const reply = answer.body;
    if (answer.status === 200 && reply.exists) {
      existing = reply.exists;
      offerWords.replaceChildren(
        reply.words.replace(reply.exists.title, ''),
        el('a', { href: '/page/' + encodeURIComponent(reply.exists.id) }, reply.exists.title));
      offer.hidden = false;
      offer.scrollIntoView({ block: 'nearest' });
      Delve.say(said, '');
      return;
    }
    if (answer.status === 200 && reply.ok) {
      hideOffer();
      // Linking an existing page writes only the link: the lines after the
      // title stay in the box, so nothing dictated is lost.
      const rest = choice === 'link' ? text.split('\n').slice(1).join('\n').trim() : '';
      note.value = rest;
      Delve.store.set(NOTE, rest);
      if (!rest) {
        question.checked = false;
        Delve.store.set(QUESTION, '');
      }
      said.replaceChildren();
      said.className = 'said ok';
      said.append(reply.what + '. ', reply.id ? el('a', { href: '/page/' + encodeURIComponent(reply.id) }, 'Open it') : '');
      if (rest) said.append(' The rest of your note is still in the box.');
      return;
    }
    if (answer.status === 409 && reply.page) {
      // Kept as a draft on the server too; the box keeps it here.
      location.href = reply.page;
      return;
    }
    Delve.say(said, reply.refused || "Couldn't save. Your draft is still here.", 'alarm');
  }

  saveButton.addEventListener('click', () => send());
  document.getElementById('offer-link').addEventListener('click', () => send('link'));
  document.getElementById('offer-new').addEventListener('click', () => send('new'));

  // ---- back where he left it ----

  note.value = Delve.store.get(NOTE) || '';
  question.checked = Delve.store.get(QUESTION) === '1';
  try { parent = JSON.parse(Delve.store.get(PARENT) || 'null'); } catch (e) { parent = null; }
  const asked = new URLSearchParams(location.search);
  if (asked.get('parent')) setParent({ id: asked.get('parent'), title: asked.get('title') || asked.get('parent') });
  // Share from another app (the manifest's share_target): its title, words
  // and link go into the box, below anything already there, and leave the
  // address so a reload doesn't paste them twice. A share goes to the Inbox
  // (decision Nov 29 2026), not the last parent picked. Saving stays his tap.
  let shared = [];
  for (const key of ['share_title', 'share_text', 'share_url']) {
    const value = (asked.get(key) || '').trim();
    if (!value || shared.some((s) => s.includes(value))) continue;
    // A later value that holds an earlier one (X's text holds its title) replaces it.
    shared = shared.filter((s) => !value.includes(s));
    shared.push(value);
  }
  if (shared.length) {
    if (!asked.get('parent')) setParent(null);
    const before = note.value.trim();
    note.value = (before ? before + '\n\n' : '') + shared.join('\n');
    Delve.store.set(NOTE, note.value);
    history.replaceState(null, '', '/capture');
    Delve.say(said, 'Shared into the box. Check it, then Save.');
  }
  showParent();
  note.focus();
  note.setSelectionRange(note.value.length, note.value.length);
})();
