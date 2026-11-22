/*
 * The contact form: sent by the server (contact.php, SMTP), never through an e-mail
 * link, so the address stays out of the page and out of spam lists.
 *
 * The topic can be prefilled from a link — the crypto panel's "Send the transaction"
 * arrives with contact.html?topic=crypto&coin=…&amount=…&txid=… — and the subject
 * preview always starts with "Variable MU Compressor", so replies can be filtered.
 */
(function () {
  'use strict';

  var cfgEl = document.getElementById('contact-config');
  if (!cfgEl) return;
  var cfg = JSON.parse(cfgEl.textContent);
  var f = document.getElementById('contact');
  var $ = function (id) { return document.getElementById(id); };
  $('f-ts').value = String(Math.floor(Date.now() / 1000));

  // prefill from a link
  var q = new URLSearchParams(location.search);
  ['topic', 'coin', 'amount', 'txid', 'holder', 'email', 'subject'].forEach(function (k) {
    var v = q.get(k);
    if (v === null) return;
    var el = $('f-' + k);
    if (!el) return;
    if (el.tagName === 'SELECT') {
      var safe = v.replace(/"/g, '');
      if (el.querySelector('option[value="' + safe + '"]')) el.value = safe;
    } else {
      el.value = v;
    }
  });

  // Must stay identical to contact_subject() in contact.php.
  function subject() {
    var topic = $('f-topic').value;
    var s = $('f-subject').value.trim().replace(/\s+/g, ' ');
    var out = 'Variable MU Compressor - ' + (cfg.topics[topic] || cfg.topics.general);
    if (topic === 'crypto') {
      var coin = $('f-coin').value, tx = $('f-txid').value.trim();
      out += ' ' + coin + (tx ? ' ' + tx.slice(0, 14) + (tx.length > 14 ? '…' : '') : '');
    }
    if (s) out += ' - ' + s;
    return out.slice(0, 180);
  }

  function refresh() {
    var crypto = $('f-topic').value === 'crypto';
    $('crypto-fields').hidden = !crypto;
    $('f-txid').required = crypto;
    $('f-subject').required = !crypto;
    $('subject-preview').textContent = subject();
  }
  ['f-topic', 'f-subject', 'f-coin', 'f-txid'].forEach(function (id) {
    $(id).addEventListener('input', refresh);
    $(id).addEventListener('change', refresh);
  });
  refresh();

  function show(kind, text) {
    $('c-ok').hidden = true;
    $('c-err').hidden = true;
    if (!kind) return;
    var box = kind === 'ok' ? $('c-ok') : $('c-err');
    box.textContent = text;
    box.hidden = false;
  }

  f.addEventListener('submit', function (e) {
    e.preventDefault();
    show(null);
    var crypto = $('f-topic').value === 'crypto';
    var ok = $('f-name').value.trim().length > 1 &&
      /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test($('f-email').value.trim()) &&
      (crypto ? $('f-txid').value.trim().length > 5
              : ($('f-message').value.trim().length > 2 && $('f-subject').value.trim().length > 0));
    if (!ok) {
      show('err', crypto
        ? 'Give your name, your e-mail address and the transaction id.'
        : 'Give your name, your e-mail address, a subject and a message.');
      return;
    }
    var btn = $('f-send'), label = btn.querySelector('span');
    btn.disabled = true;
    label.textContent = 'Sending…';
    fetch(f.action, { method: 'POST', body: new FormData(f), headers: { 'Accept': 'application/json' } })
      .then(function (r) { return r.json(); })
      .then(function (j) {
        if (j && j.ok) {
          f.reset();
          $('f-ts').value = String(Math.floor(Date.now() / 1000));
          refresh();
          show('ok', 'Thank you — the message is on its way. An answer comes to the address you gave, usually within a day.');
          $('c-ok').scrollIntoView({ block: 'center', behavior: 'smooth' });
          return;
        }
        throw new Error(j && j.error);
      })
      .catch(function (err) {
        var m = err && err.message;
        show('err', m === 'invalid'
          ? 'Something in the form is not complete. Check the fields and send again.'
          : m === 'rate'
            ? 'Too many messages from this address in the last quarter of an hour. Try again later.'
            : 'The message could not be sent. Write to contact@nikkoid.com instead.');
      })
      .then(function () {
        btn.disabled = false;
        label.textContent = 'Send';
      });
  });
})();
