// Find: one box, the window's matching (Ctrl+N's), results as a list.
'use strict';

(() => {
  const box = document.getElementById('q');
  const list = document.getElementById('results');
  const said = document.getElementById('said');
  const KEY = 'delve-web.find.q';
  let timer = null;
  let asked = 0;

  async function find() {
    const text = box.value.trim();
    Delve.store.set(KEY, box.value);
    const mine = ++asked;
    if (!text) {
      list.replaceChildren();
      Delve.say(said, 'Type a few words of a title.');
      return;
    }
    let answer;
    try {
      answer = await Delve.get('/api/find?q=' + encodeURIComponent(text));
    } catch (e) {
      Delve.say(said, "Couldn't reach Delve, or its sign-in ran out: reload the page.", 'alarm');
      return;
    }
    if (mine !== asked) return; // a newer find is on its way
    const results = answer.body.results || [];
    list.replaceChildren(...results.map(Delve.row));
    Delve.say(said, results.length ? '' : 'Nothing matches “' + text + '”.');
  }

  Delve.onText(box, () => {
    clearTimeout(timer);
    timer = setTimeout(find, 150);
  });
  box.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
      clearTimeout(timer);
      find();
    }
  });

  box.value = Delve.store.get(KEY) || '';
  if (box.value) find();
  box.focus();
})();
