/*
 * Sending a crypto claim to the shop's own claim.php.
 *
 * A mail from the buyer's own mailbox cannot carry a UID that our server signed, so
 * the claim goes to claim.php on this site instead: it re-prices the order, mints the
 * UID with the secret shared with the licence manager, e-mails it to Nikkoid and hands
 * the UID back so the buyer can quote it.
 *
 * Exposed as window.NKClaim:
 *   NKClaim.product()            the product id claim.php expects ("variablemu")
 *   NKClaim.submit(payload)      Promise of the server's JSON reply
 *   NKClaim.say(el, text, ok)    write a line into a result box
 *   NKClaim.txid(value)          the 64 hex characters of a transaction id, or ''
 *
 * No dependency, no build step: plain ES5 so the oldest browsers the site supports work.
 */
(function () {
  'use strict';

  function cfg() {
    var el = document.getElementById('buy-config');
    if (!el) return {};
    try { return JSON.parse(el.textContent); } catch (e) { return {}; }
  }

  // "Variable MU Compressor" -> "variablemu": the id claim-lib.php lists.
  function product() {
    var p = cfg().product || 'variablemu';
    return String(p).toLowerCase().replace(/[^a-z0-9]/g, '');
  }

  function submit(payload) {
    var body = {
      product: product(),
      first: payload.first || '',
      last: payload.last || '',
      email: payload.email || '',
      coin: payload.coin || '',
      address: payload.address || '',
      amount: payload.amount || '',
      units: payload.units || '',
      txid: payload.txid || '',
      licence: payload.licence || 'personal',
      seats: payload.seats || 1,
      // the honeypot: a real buyer never fills this, a bot often does
      website: ''
    };
    return fetch(payload.endpoint || 'claim.php', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Accept': 'application/json' },
      body: JSON.stringify(body),
      credentials: 'same-origin'
    }).then(function (r) {
      return r.json().catch(function () {
        throw new Error('The shop answered ' + r.status + ' instead of a confirmation. Write to contact@nikkoid.com.');
      });
    }).then(function (j) {
      if (!j || j.ok !== true) throw new Error((j && j.error) ? j.error : 'The claim was refused.');
      return j;
    });
  }

  function say(el, text, ok) {
    if (!el) return;
    el.textContent = text;
    el.className = 'warn-box ' + (ok ? 'ok' : 'bad');
    el.hidden = false;
  }

  /** The 64 hexadecimal characters of a transaction id, or '' when it is not one. */
  function txid(v) {
    var s = String(v || '').trim().toLowerCase().replace(/^0x/, '');
    return /^[0-9a-f]{64}$/.test(s) ? s : '';
  }

  window.NKClaim = { product: product, submit: submit, say: say, txid: txid };
})();
