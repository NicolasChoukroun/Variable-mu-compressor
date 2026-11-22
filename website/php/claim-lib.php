<?php
/**
 * Nikkoid crypto claim — the pure part: the UID, the price table, the SMTP client
 * and the small helpers the contact form shares.
 *
 * Kept apart from claim.php so it can be loaded by a test script without handling a
 * request. claim.php and contact.php are the endpoints; this file has no side effects.
 *
 * The UID algorithm is documented in license_manager/src/uid.rs and must stay
 * byte-for-byte identical to uid::mint() there: a claim is accepted only when the
 * manager re-mints the same characters from the plain-text fields of the e-mail.
 *
 * PHP 7.2+ (and 8.x): no str_contains, no arrow functions, no match.
 */

const UID_VERSION = 1;
const UID_PREFIX = 'NKK';
const UID_ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
const UID_MAC_HEADER = "NKKOID-CLAIM-1\n";
const UID_BODY = 12;
const UID_TOTAL = 20;

/** Must match PRODUCTS in license_manager/src/uid.rs, in the same order, index for
 *  index. Append only: a product's index is part of every claim UID. */
const CLAIM_PRODUCTS = ['nikkomander', 'nikedit', 'nikpak', 'niksql', 'nikkosynth', 'nikverb', 'hexawar', 'nikverb-vc01', 'nikverb-vc02', 'variablemu'];

/** The coins we take, and which address family each one pays to. */
const CLAIM_NETWORKS = [
    'BTC'        => ['label' => 'Bitcoin network',          'family' => 'BTC',  'stable' => false],
    'ETH'        => ['label' => 'Ethereum (ERC-20)',        'family' => 'EVM',  'stable' => false],
    'BNB'        => ['label' => 'BNB Smart Chain (BEP-20)', 'family' => 'EVM',  'stable' => false],
    'TRX'        => ['label' => 'TRON (TRC-20)',            'family' => 'TRON', 'stable' => false],
    'USDT-TRC20' => ['label' => 'TRON (TRC-20)',            'family' => 'TRON', 'stable' => true],
    'USDT-ERC20' => ['label' => 'Ethereum (ERC-20)',        'family' => 'EVM',  'stable' => true],
    'USDT-BEP20' => ['label' => 'BNB Smart Chain (BEP-20)', 'family' => 'EVM',  'stable' => true],
    'USDC-ERC20' => ['label' => 'Ethereum (ERC-20)',        'family' => 'EVM',  'stable' => true],
    'USDC-BEP20' => ['label' => 'BNB Smart Chain (BEP-20)', 'family' => 'EVM',  'stable' => true],
];

/** The normalisation shared with uid.rs: whitespace runs collapsed, ends trimmed, A-Z lowered. */
function uid_normalize($s)
{
    $s = preg_replace('/[ \t\r\n]+/', ' ', (string) $s);
    $s = trim((string) $s);
    return strtr($s, 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz');
}

function b32_encode($data)
{
    $out = '';
    $acc = 0;
    $bits = 0;
    $n = strlen($data);
    for ($i = 0; $i < $n; $i++) {
        $acc = ($acc << 8) | ord($data[$i]);
        $bits += 8;
        while ($bits >= 5) {
            $bits -= 5;
            $out .= UID_ALPHABET[($acc >> $bits) & 31];
        }
        $acc &= (1 << $bits) - 1;   // keep the register small: PHP ints overflow into float
    }
    if ($bits > 0) {
        $out .= UID_ALPHABET[($acc << (5 - $bits)) & 31];
    }
    return $out;
}

/**
 * Mint the claim UID. Mirrors uid::mint() in license_manager/src/uid.rs.
 * $kind: 1 personal, 2 company.
 */
function claim_mint($secret, $product, $kind, $seats, $first, $last, $email, $now, $nonce)
{
    $idx = array_search($product, CLAIM_PRODUCTS, true);
    if ($idx === false) {
        throw new InvalidArgumentException('unknown product');
    }
    if ($kind !== 1 && $kind !== 2) {
        throw new InvalidArgumentException('bad licence type');
    }
    if ($kind === 1) {
        $seats = 1;
    }
    $seats = max(1, min(65535, (int) $seats));

    $head = chr(UID_VERSION) . chr($idx) . chr($kind)
        . pack('n', $seats)
        . substr(pack('J', $now), 3)        // low 40 bits of the big-endian 64-bit time
        . pack('n', $nonce & 0xFFFF);

    $msg = UID_MAC_HEADER . $head
        . uid_normalize($first) . "\n"
        . uid_normalize($last) . "\n"
        . uid_normalize($email);
    $tag = hash_hmac('sha256', $msg, $secret, true);

    $payload = $head . substr($tag, 0, UID_TOTAL - UID_BODY);
    return UID_PREFIX . '-' . implode('-', str_split(b32_encode($payload), 4));
}

/** Price in USD from this product's own table — the browser's figure is never trusted. */
function claim_price($prices, $kind, $seats)
{
    if ($kind === 1) {
        $p = (float) (isset($prices['personal']) ? $prices['personal'] : 0);
        return [$p, $p];
    }
    $seats = max(1, (int) $seats);
    $tiers = isset($prices['tiers']) ? $prices['tiers'] : [];
    usort($tiers, static function ($a, $b) {
        return $a[0] <=> $b[0];
    });
    $per = null;
    foreach ($tiers as $t) {
        if ($seats >= (int) $t[0]) {
            $per = (float) $t[1];
        }
    }
    if ($per === null) {
        $per = $tiers ? (float) $tiers[0][1] : (float) (isset($prices['personal']) ? $prices['personal'] : 0);
    }
    return [$per, $per * $seats];
}

// ------------------------------------------------------------------ helpers

/** One line of input: no CR/LF, runs of spaces collapsed, cut to $max. */
function clean_line($v, $max)
{
    $s = is_string($v) ? $v : '';
    $s = str_replace(["\r", "\n", "\0"], ' ', $s);
    $s = preg_replace('/[ \t]+/u', ' ', $s);
    return trim(mb_substr((string) $s, 0, $max));
}

/** A multi-line message, kept as typed but bounded. */
function clean_text($v, $max)
{
    $s = is_string($v) ? str_replace("\r\n", "\n", $v) : '';
    $s = str_replace("\0", '', $s);
    $s = preg_replace("/\n{3,}/", "\n\n", $s);
    return trim(mb_substr((string) $s, 0, $max));
}

function valid_email($s)
{
    return (bool) filter_var((string) $s, FILTER_VALIDATE_EMAIL);
}

function wants_json()
{
    $accept = strtolower((string) ($_SERVER['HTTP_ACCEPT'] ?? ''));
    return strpos($accept, 'application/json') !== false;
}

function json_out($data, $code = 200)
{
    http_response_code($code);
    header('Content-Type: application/json; charset=utf-8');
    echo json_encode($data, JSON_UNESCAPED_UNICODE);
    exit;
}

// ------------------------------------------------------------------ SMTP

function smtp_read($fp)
{
    $out = '';
    while (($line = fgets($fp, 1024)) !== false) {
        $out .= $line;
        if (strlen($line) < 4 || $line[3] !== '-') {
            break;
        }
    }
    return $out;
}

function smtp_expect($fp, $code)
{
    $r = smtp_read($fp);
    if ((int) substr($r, 0, 3) !== $code) {
        throw new RuntimeException('SMTP said: ' . trim($r));
    }
}

/** Connect, greet, STARTTLS when asked, log in. Returns the socket. */
function smtp_open($m)
{
    $host = (string) (isset($m['smtp_host']) ? $m['smtp_host'] : '');
    $port = (int) (isset($m['smtp_port']) ? $m['smtp_port'] : 0);
    $sec = strtolower((string) (isset($m['smtp_security']) ? $m['smtp_security'] : 'ssl'));
    if ($host === '' || $port === 0) {
        throw new RuntimeException('no SMTP server configured');
    }
    $ctx = stream_context_create(['ssl' => ['verify_peer' => true, 'verify_peer_name' => true, 'SNI_enabled' => true]]);
    $remote = ($sec === 'ssl' ? 'ssl://' : 'tcp://') . $host . ':' . $port;
    $errno = 0;
    $errstr = '';
    $fp = @stream_socket_client($remote, $errno, $errstr, 20, STREAM_CLIENT_CONNECT, $ctx);
    if (!$fp) {
        throw new RuntimeException("cannot reach $host:$port ($errstr)");
    }
    stream_set_timeout($fp, 20);
    smtp_expect($fp, 220);
    $hostPart = parse_url((string) (isset($m['from']) ? $m['from'] : 'localhost'), PHP_URL_HOST);
    $ehlo = 'EHLO ' . ($hostPart ? $hostPart : 'localhost');
    fwrite($fp, $ehlo . "\r\n");
    $caps = smtp_read($fp);
    if (substr($caps, 0, 3) !== '250') {
        throw new RuntimeException('EHLO refused: ' . trim($caps));
    }
    if ($sec === 'starttls') {
        fwrite($fp, "STARTTLS\r\n");
        smtp_expect($fp, 220);
        if (!stream_socket_enable_crypto($fp, true, STREAM_CRYPTO_METHOD_TLS_CLIENT)) {
            throw new RuntimeException('STARTTLS failed');
        }
        fwrite($fp, $ehlo . "\r\n");
        $caps = smtp_read($fp);
        if (substr($caps, 0, 3) !== '250') {
            throw new RuntimeException('EHLO after STARTTLS refused: ' . trim($caps));
        }
    }
    $user = (string) (isset($m['smtp_user']) ? $m['smtp_user'] : '');
    if ($user !== '') {
        fwrite($fp, "AUTH LOGIN\r\n");
        smtp_expect($fp, 334);
        fwrite($fp, base64_encode($user) . "\r\n");
        smtp_expect($fp, 334);
        fwrite($fp, base64_encode((string) (isset($m['smtp_pass']) ? $m['smtp_pass'] : '')) . "\r\n");
        smtp_expect($fp, 235);
    }
    return $fp;
}

function smtp_send($m, $to, $subject, $body, $replyTo)
{
    $from = (string) (isset($m['from']) ? $m['from'] : '');
    $fromName = (string) (isset($m['from_name']) ? $m['from_name'] : '');
    $fp = smtp_open($m);
    try {
        fwrite($fp, "MAIL FROM:<$from>\r\n");
        smtp_expect($fp, 250);
        fwrite($fp, "RCPT TO:<$to>\r\n");
        smtp_expect($fp, 250);
        fwrite($fp, "DATA\r\n");
        smtp_expect($fp, 354);

        $headers = [];
        $headers[] = 'Date: ' . date('r');
        $headers[] = 'From: ' . ($fromName !== '' ? '=?UTF-8?B?' . base64_encode($fromName) . '?= ' : '') . "<$from>";
        $headers[] = "To: <$to>";
        if ($replyTo !== null && valid_email($replyTo)) {
            $headers[] = "Reply-To: <$replyTo>";
        }
        $headers[] = 'Subject: =?UTF-8?B?' . base64_encode($subject) . '?=';
        $headers[] = 'MIME-Version: 1.0';
        $headers[] = 'Content-Type: text/plain; charset=UTF-8';
        $headers[] = 'Content-Transfer-Encoding: 8bit';
        $headers[] = 'Message-ID: <' . bin2hex(random_bytes(12)) . '@' . (explode('@', $from)[1] ?? 'nikkoid.com') . '>';

        $data = implode("\r\n", $headers) . "\r\n\r\n" . str_replace("\n", "\r\n", $body);
        $data = preg_replace('/^\./m', '..', $data);      // dot-stuffing
        fwrite($fp, $data . "\r\n.\r\n");
        smtp_expect($fp, 250);
        fwrite($fp, "QUIT\r\n");
        @fgets($fp, 1024);
    } finally {
        @fclose($fp);
    }
}

/** Per-IP throttle, so an endpoint cannot be used to flood the inbox. */
function claim_rate_limited($max, $window)
{
    $dir = sys_get_temp_dir() . '/nkk-claim';
    if (!is_dir($dir) && !@mkdir($dir, 0700, true) && !is_dir($dir)) {
        return false;
    }
    $key = $dir . '/' . sha1(isset($_SERVER['REMOTE_ADDR']) ? (string) $_SERVER['REMOTE_ADDR'] : '?');
    $now = time();
    $hits = [];
    if (is_file($key)) {
        $hits = array_filter((array) json_decode((string) @file_get_contents($key), true), static function ($t) use ($now, $window) {
            return is_int($t) && $now - $t < $window;
        });
    }
    if (count($hits) >= $max) {
        return true;
    }
    $hits[] = $now;
    @file_put_contents($key, json_encode(array_values($hits)), LOCK_EX);
    return false;
}
