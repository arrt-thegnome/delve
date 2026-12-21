// The phone app's service worker: what Chrome needs to install Delve, and a
// plain "can't reach the server" page when a page can't load. It keeps no
// library page: every page and every API answer comes from the server, so
// nothing on the phone goes stale.
'use strict';

const CACHE = 'delve-offline-1';
const KEPT = ['/offline', '/static/style.css', '/static/icon-192.png'];

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(KEPT)).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((names) => Promise.all(names.filter((n) => n !== CACHE).map((n) => caches.delete(n))))
      .then(() => self.clients.claim()));
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.mode === 'navigate') {
    // The network first, always; the offline page only when it fails. An
    // Access sign-in redirect passes through untouched.
    event.respondWith(fetch(request).catch(() => caches.match('/offline')));
    return;
  }
  // The offline page's own style and icon, when the network is gone.
  if (request.method === 'GET' && KEPT.includes(new URL(request.url).pathname)) {
    event.respondWith(fetch(request).catch(() => caches.match(request)));
  }
});
