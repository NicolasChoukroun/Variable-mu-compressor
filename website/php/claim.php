<?php
/**
 * Nikkoid crypto claim endpoint — deployed beside buy.html, together with
 * claim-lib.php.
 *
 * The buy page posts the coin, the network, the amount, the transaction id and the
 * buyer's first name, last name and e-mail address here. This file:
 *
 *   1. recomputes the price from its own table (the browser's figure is ignored),
 *   2. mints a claim UID with a secret shared with the Nikkoid licence manager,
 *   3. e-mails the claim to nikko@nikkoid.com by SMTP,
 *   4. hands the UID back to the page, so the buyer can quote it.
 *
 * The manager re-mints the UID from the plain-text fields of that e-mail: if the
 * product, the seats, the name or the address were edited on the way, the two do not
 * match and the claim is refused before any licence is issued. The algorithm lives in
 * claim-lib.php and license_manager/src/uid.rs and must stay identical.
 *
 * Configuration is claim-config.php next to this file (never committed):
 *
 *   return [
 *     'product'      => 'variablemu',
 *     'product_name' => 'Variable MU Compressor',
 *     'uid_secret'   => '64 random hex characters, the same as in the manager',
 *     'prices'       => ['personal' => 49.0],
 *     'addresses'    => ['BTC' => 'bc1q...', 'EVM' => '0x...', 'TRON' => 'T...'],
 *     'mail' => [
 *       'to' => 'nikko@nikkoid.com', 'from' => 'shop@nikkoid.com', 'from_name' => 'Nikkoid Shop',
 *       'smtp_host' => '...', 'smtp_port' => 465, 'smtp_security' => 'ssl',
 *       'smtp_user' => '...', 'smtp_pass' => '...',
 *     ],
 *   ];
 *
 * Without claim-config.php it refuses to run: there is no fallback secret.
 * PHP 7.2+ (and 8.x).
 */

require __DIR__ . '/claim-lib.php';

function claim_fail($code, $msg)
{
    http_response_code($code);
    header('Content-Type: application/json; charset=utf-8');
    echo json_encode(['ok' => false, 'error' => $msg], JSON_UNESCAPED_UNICODE);
    exit;
}

$cfgFile = __DIR__ . '/claim-config.php';
if (!is_file($cfgFile)) {
    claim_fail(503, 'The shop is not configured to take crypto payments yet.');
}
$cfg = require $cfgFile;
if (!is_array($cfg) || empty($cfg['uid_secret']) || empty($cfg['product'])) {
    claim_fail(503, 'The shop configuration is incomplete.');
}

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'POST') {
    claim_fail(405, 'POST only.');
}

$raw = (string) file_get_contents('php://input');
$in = $_POST;
$ct = strtolower((string) ($_SERVER['CONTENT_TYPE'] ?? ''));
if (strpos($ct, 'application/json') !== false) {
    $j = json_decode($raw, true);
    if (is_array($j)) {
        $in = $j;
    }
}
if (!$in) {
    $q = [];
    parse_str($raw, $q);
    $in = $q;
}

// honeypot: bots get a plausible answer and nothing else happens
if (trim((string) ($in['website'] ?? '')) !== '') {
    claim_fail(400, 'rejected');
}

if (claim_rate_limited(8, 3600)) {
    // No address is published: the form is the way back.
    claim_fail(429, 'Too many claims from this address in the last hour. Send the contact form if this is a mistake.');
}

$product = (string) $cfg['product'];
if (clean_line($in['product'] ?? '', 40) !== $product) {
    claim_fail(400, 'This claim does not belong to this product.');
}

$first = clean_line($in['first'] ?? '', 60);
$last = clean_line($in['last'] ?? '', 60);
$email = clean_line($in['email'] ?? '', 190);
$coin = strtoupper(clean_line($in['coin'] ?? '', 20));
$txid = strtolower(clean_line($in['txid'] ?? '', 90));
// **One licence, one person.** The product sells no seat tiers, so a page that asks
// for a company licence is ignored rather than priced: the manager would refuse it in
// any case, and there is nothing to review.
$licence = 1;
$seats = 1;
$units = clean_line($in['units'] ?? '', 30);
$note = clean_line($in['note'] ?? '', 400);

if (mb_strlen($first) < 1 || mb_strlen($last) < 1) {
    claim_fail(422, 'Please give your first name and your last name.');
}
if (!valid_email($email)) {
    claim_fail(422, 'Please give a valid e-mail address: it is where your licence key is sent.');
}
if (!isset(CLAIM_NETWORKS[$coin])) {
    claim_fail(422, 'Please choose a coin and its network.');
}
$net = CLAIM_NETWORKS[$coin];

// the address must be ours for that network, so a tampered page cannot redirect a payment
$ours = (string) ($cfg['addresses'][$net['family']] ?? '');
$posted = trim((string) ($in['address'] ?? ''));
if ($ours !== '' && $posted !== '' && strcasecmp($posted, $ours) !== 0) {
    claim_fail(409, 'The receiving address has changed. Reload the page, copy the address again, then send.');
}

$txid = (string) preg_replace('/^0x/', '', $txid);
if (!preg_match('/^[0-9a-f]{64}$/', $txid)) {
    claim_fail(422, 'That is not a transaction id: it should be 64 hexadecimal characters (with or without 0x).');
}

list($per, $total) = claim_price((array) ($cfg['prices'] ?? []), $licence, $seats);
if ($total <= 0) {
    claim_fail(503, 'The price table is missing from the shop configuration.');
}

try {
    $uid = claim_mint((string) $cfg['uid_secret'], $product, $licence, $seats, $first, $last, $email, time(), random_int(0, 0xFFFF));
} catch (Throwable $e) {
    error_log('claim.php: ' . $e->getMessage());
    claim_fail(500, 'Could not build the claim reference.');
}

$body = "NIKKOID-CLAIM/1\n"
    . "UID: $uid\n"
    . "PRODUCT: $product\n"
    . 'PRODUCT NAME: ' . (string) ($cfg['product_name'] ?? $product) . "\n"
    . "FIRST: $first\n"
    . "LAST: $last\n"
    . "EMAIL: $email\n"
    . "COIN: $coin\n"
    . 'NETWORK: ' . $net['label'] . "\n"
    . 'ADDRESS: ' . $ours . "\n"
    . 'AMOUNT USD: ' . number_format($total, 2, '.', '') . "\n"
    . 'PER SEAT USD: ' . number_format($per, 2, '.', '') . "\n"
    . "LICENCE: personal\n"
    . "SEATS: 1\n"
    . "TXID: $txid\n"
    . 'UNITS SENT: ' . ($units !== '' ? $units : '(not given)') . "\n"
    . 'NOTE: ' . ($note !== '' ? $note : '-') . "\n"
    . 'SENT FROM: ' . ($_SERVER['REMOTE_ADDR'] ?? '?') . ' at ' . gmdate('Y-m-d\TH:i:s\Z') . "\n"
    . "END\n";

$subject = '[' . (string) ($cfg['product_name'] ?? $product) . '] crypto claim ' . $uid;
try {
    smtp_send((array) ($cfg['mail'] ?? []), (string) ($cfg['mail']['to'] ?? 'nikko@nikkoid.com'), $subject, $body, $email);
} catch (Throwable $e) {
    error_log('claim.php: ' . $e->getMessage());
    claim_fail(502, 'The claim could not be e-mailed. Send the contact form with this transaction id and it will be found: ' . $txid);
}

header('Content-Type: application/json; charset=utf-8');
echo json_encode([
    'ok' => true,
    'uid' => $uid,
    'product' => $product,
    'amount_usd' => number_format($total, 2, '.', ''),
    'licence' => 'personal',
    'seats' => 1,
    'network' => $net['label'],
    'txid' => $txid,
], JSON_UNESCAPED_UNICODE);
