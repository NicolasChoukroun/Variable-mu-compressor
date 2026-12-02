/*
 * The Variable MU Compressor shop: one licence, one price, paid in crypto.
 *
 * The amount shown here is for the buyer's eyes only. claim.php re-prices the order
 * from its own table before it mints a claim, so a page that has been edited in a
 * browser cannot ask for a cheaper licence.
 *
 * No dependency and no build step: plain ES5, the same as every other Nikkoid shop.
 */
(function () {
  'use strict';

  var cfgEl = document.getElementById('buy-config');
  if (!cfgEl) return;
  var cfg = JSON.parse(cfgEl.textContent);
  var $ = function (id) { return document.getElementById(id); };
  var PRICE = cfg.price;

  // ---------- the order ----------
  function details() {
    var f = function (id) { var e = $(id); return e ? e.value.trim().replace(/\s+/g, ' ') : ''; };
    var first = f('first'), last = f('last');
    return { first: first, last: last, name: (first + ' ' + last).trim(), email: f('email') };
  }
  function validName(o) { return o.name.length >= 2; }
  function validEmail(o) { return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(o.email); }

  // ---------- crypto ----------
  var rates = {}, ratesState = 'idle', current = null;
  function coin() { var c = document.querySelector('input[name="coin"]:checked'); return c ? c.value : null; }

  function fetchRates() {
    if (ratesState !== 'idle') return;
    var ids = [];
    Object.keys(cfg.crypto).forEach(function (k) {
      var c = cfg.crypto[k];
      if (!c.stable && c.coingecko && ids.indexOf(c.coingecko) < 0) ids.push(c.coingecko);
    });
    if (!ids.length) return;
    ratesState = 'loading';
    fetch('https://api.coingecko.com/api/v3/simple/price?vs_currencies=usd&ids=' + ids.join(','))
      .then(function (r) { return r.json(); })
      .then(function (j) {
        ids.forEach(function (id) { if (j[id] && j[id].usd) rates[id] = j[id].usd; });
        ratesState = 'done';
        updateCrypto();
      })
      .catch(function () { ratesState = 'error'; updateCrypto(); });
  }

  function say(el, text, ok) {
    if (!el) return;
    el.textContent = text;
    el.className = 'warn-box ' + (ok ? 'ok' : 'bad');
    el.hidden = false;
  }

  function updateCrypto() {
    var key = coin();
    if (!key) return;
    var c = cfg.crypto[key];
    var sym = c.symbol || key;
    var amount = null, rateTxt = '';
    if (c.stable) {
      amount = PRICE.toFixed(c.decimals || 2);
      rateTxt = 'Priced one to one with the dollar.';
    } else {
      fetchRates();
      var r = rates[c.coingecko];
      if (r) {
        var a = PRICE / r, d = c.decimals || 6, m = Math.pow(10, d);
        amount = (Math.ceil(a * m) / m).toFixed(d);
        rateTxt = 'At about $' + Math.round(r).toLocaleString('en-US') + ' per ' + sym +
          '. The rate moves: send within the hour, or expect to top it up.';
      } else {
        rateTxt = ratesState === 'error'
          ? 'The live rate could not be read. Send the dollar amount converted at your wallet’s rate.'
          : 'Reading the live rate…';
      }
    }
    // With no rate to convert at, say what the price is rather than leave a dash: the
    // buyer can still pay, and the claim checks the dollar figure, not this line.
    $('c-amount').textContent = amount ? amount + ' ' + sym
      : (ratesState === 'error' ? 'US$' + PRICE.toFixed(2) + ' in ' + sym : '…');
    $('c-rate').textContent = rateTxt;
    $('c-network').textContent = c.network;
    $('c-address').textContent = c.address;
    current = { coin: key, network: c.network, amount: amount ? amount + ' ' + sym : '', address: c.address };

    $('c-warn').textContent = 'Send ' + sym + ' on ' + c.network + ' only. A transfer on another network is lost, and it cannot be refunded.';
    $('c-warn').className = 'warn-box';

    var uri = c.address;
    if (c.uri === 'bitcoin' && amount) uri = 'bitcoin:' + c.address + '?amount=' + amount;
    if (window.qrcode) {
      var qr = qrcode(0, 'M');
      qr.addData(uri);
      qr.make();
      $('c-qr').innerHTML = qr.createSvgTag({ cellSize: 4, margin: 0, scalable: true });
    }
  }

  document.querySelectorAll('input[name="coin"]').forEach(function (r) {
    r.addEventListener('change', updateCrypto);
  });
  ['first', 'last', 'email'].forEach(function (id) {
    if ($(id)) $(id).addEventListener('input', updateCrypto);
  });

  var copy = $('c-copy');
  if (copy) {
    copy.addEventListener('click', function () {
      var b = this, label = b.querySelector('span'), text = $('c-address').textContent;
      var done = function () {
        var old = label.textContent;
        label.textContent = 'Copied';
        setTimeout(function () { label.textContent = old; }, 1400);
      };
      (navigator.clipboard ? navigator.clipboard.writeText(text) : Promise.reject())
        .then(done)
        .catch(function () {
          var r = document.createRange();
          r.selectNodeContents($('c-address'));
          var s = getSelection();
          s.removeAllRanges();
          s.addRange(r);
        });
    });
  }

  // ---------- the claim: the transaction id, and a reference back ----------
  var send = $('c-send');
  if (send) {
    send.addEventListener('click', function () {
      var out = $('c-result'), o = details(), c = current, btn = this;
      if (!c) return;
      if (!validName(o)) { say(out, 'Enter your first name and last name first: the licence is issued to that name.', false); $('first').focus(); return; }
      if (!validEmail(o)) { say(out, 'Enter the e-mail address the licence key should be sent to.', false); $('email').focus(); return; }
      var tx = NKClaim.txid($('c-txid') ? $('c-txid').value : '');
      if (!tx) {
        say(out, 'Paste the transaction id of your payment: it is 64 characters, and your wallet shows it once the transfer is sent.', false);
        if ($('c-txid')) $('c-txid').focus();
        return;
      }
      btn.setAttribute('aria-busy', 'true');
      say(out, 'Checking with the shop…', true);
      NKClaim.submit({
        first: o.first, last: o.last, email: o.email, coin: c.coin,
        address: c.address, amount: c.amount, units: c.amount,
        txid: tx, licence: 'personal', seats: 1
      }).then(function (j) {
        say(out, 'Thank you. Your claim reference is ' + j.uid + '. We check the transaction on the ' +
          'blockchain and send your licence key to ' + o.email + ' as soon as it settles. ' +
          'Keep this reference: it is also in the confirmation e-mail.', true);
      }).catch(function (e) {
        say(out, (e && e.message) || 'The claim could not be sent. Send the contact form with your transaction id and it will be found.', false);
      }).then(function () { btn.removeAttribute('aria-busy'); });
    });
  }

  $('c-amount').textContent = PRICE.toFixed(2) + ' USD';
  updateCrypto();
})();
