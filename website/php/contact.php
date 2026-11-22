<?php
/**
 * Variable MU Compressor contact form (contact.html posts here). The message is sent
 * by SMTP, to an address that is never shown on the web site: the mail settings are
 * the shop's own, in claim-config.php beside this file (outside the web root).
 *
 * Every e-mail sent has "Variable MU Compressor" at the start of its subject, so it
 * can be filtered. Answers JSON to fetch(), or redirects back to the page when
 * JavaScript is off. PHP 7.2+ (and 8.x).
 */
require __DIR__ . '/claim-lib.php';

const TOPICS = [
    'general' => 'General question',
    'licence' => 'Licence and registration',
    'purchase' => 'Buying a licence',
    'crypto'  => 'Crypto payment',
    'bug'     => 'Bug report',
    'feature' => 'Feature request',
    'press'   => 'Press and partnerships',
];

/** Must stay identical to subject() in assets/js/contact.js */
function contact_subject(string $topic, string $subject, string $coin, string $txid): string
{
    $out = 'Variable MU Compressor - ' . (TOPICS[$topic] ?? TOPICS['general']);
    if ($topic === 'crypto') {
        $out .= ' ' . $coin . ($txid !== '' ? ' ' . mb_substr($txid, 0, 14) . (mb_strlen($txid) > 14 ? '…' : '') : '');
    }
    if ($subject !== '') $out .= ' - ' . $subject;
    return mb_substr($out, 0, 180);
}

$cfgFile = __DIR__ . '/claim-config.php';
if (!is_file($cfgFile)) {
    if (wants_json()) json_out(['ok' => false, 'error' => 'server'], 503);
    header('Location: contact.html?sent=0', true, 303);
    exit;
}
$cfg = require $cfgFile;
$mail = (array) ($cfg['mail'] ?? []);

function done(bool $ok, string $error = '')
{
    if (wants_json()) json_out(['ok' => $ok, 'error' => $error], $ok ? 200 : ($error === 'invalid' ? 422 : ($error === 'rate' ? 429 : 500)));
    header('Location: contact.html?sent=' . ($ok ? '1' : '0'), true, 303);
    exit;
}

if (($_SERVER['REQUEST_METHOD'] ?? '') !== 'POST') {
    header('Location: contact.html', true, 303);
    exit;
}

// spam traps: hidden field filled, or form sent faster than a human can type
$ts = (int) ($_POST['ts'] ?? 0);
if (trim((string) ($_POST['website'] ?? '')) !== '' || ($ts > 0 && time() - $ts < 3)) {
    done(true); // pretend success to bots
}
if (claim_rate_limited(6, 900)) done(false, 'rate');

$name    = clean_line($_POST['name'] ?? '', 120);
$email   = clean_line($_POST['email'] ?? '', 190);
$topic   = array_key_exists((string) ($_POST['topic'] ?? ''), TOPICS) ? (string) $_POST['topic'] : 'general';
$subject = clean_line($_POST['subject'] ?? '', 150);
$message = clean_text($_POST['message'] ?? '', 8000);

$crypto = [];
$coin = $txid = '';
if ($topic === 'crypto') {
    $coin = strtoupper(clean_line($_POST['coin'] ?? '', 20));
    $txid = clean_line($_POST['txid'] ?? '', 200);
    $network = isset(CLAIM_NETWORKS[$coin]) ? CLAIM_NETWORKS[$coin]['label'] : '';
    $crypto = [
        'Coin'           => $coin . ($network !== '' ? ' (' . $network . ')' : ''),
        'Amount sent'    => clean_line($_POST['amount'] ?? '', 60),
        'Transaction ID' => $txid,
        'Licence holder' => clean_line($_POST['holder'] ?? '', 120) ?: $name,
        'Key e-mail'     => $email,
    ];
}

$valid = mb_strlen($name) >= 2 && valid_email($email)
    && ($topic === 'crypto' ? mb_strlen($txid) >= 6 : (mb_strlen($message) >= 3 && $subject !== ''));
if (!$valid) done(false, 'invalid');

$fullSubject = contact_subject($topic, $subject, $coin, $txid);

$body  = "New message from the Variable MU Compressor web site\n";
$body .= str_repeat('=', 40) . "\n";
$body .= "Name:     $name\nE-mail:   $email\nTopic:    " . TOPICS[$topic] . "\n";
if ($crypto) {
    $body .= "\nCRYPTO PAYMENT - check the transaction before issuing the key:\n";
    foreach ($crypto as $k => $v) $body .= str_pad($k . ':', 16) . $v . "\n";
    $holder = str_replace('"', "'", $crypto['Licence holder']);
    $body .= "\nIssue the key with the licence manager:\n"
        . "  niklicense variablemu issue \"$holder\" $email personal 1 --ref \"crypto $coin $txid\" --provider crypto\n"
        . "Then e-mail the printed text to the customer, with Variable MU Compressor in the subject.\n";
}
if ($message !== '') $body .= "\nMessage:\n" . $message . "\n";
$body .= "\n--\nIP " . ($_SERVER['REMOTE_ADDR'] ?? '?') . ' · ' . gmdate('Y-m-d H:i') . " UTC\n";

$to = (string) ($mail['to'] ?? '');
$ok = $to !== '' && valid_email($to);
if ($ok) {
    try {
        smtp_send($mail, $to, $fullSubject, $body, $email);
    } catch (Throwable $e) {
        error_log('contact.php: ' . $e->getMessage());
        $ok = false;
    }
}

// short acknowledgement to the sender (also with the product in the subject)
if ($ok) {
    $ack = "Hello $name,\n\nWe have received your message \"$fullSubject\" and will answer as soon as possible.\n";
    if ($crypto) $ack .= "Your licence key will be sent to this address once the transaction is confirmed.\n";
    $ack .= "\nWhen you write to us again, please reply to this e-mail and keep the subject as it is.\n\n"
        . "Nicolas Choukroun - Nikkoid - https://variablemu.nikkoid.com\n";
    try {
        smtp_send($mail, $email, 'Variable MU Compressor - we received your message', $ack, null);
    } catch (Throwable $e) {
        // the message itself is delivered; the acknowledgement is a courtesy
        error_log('contact.php (ack): ' . $e->getMessage());
    }
}

done($ok, $ok ? '' : 'mail');
