<?php
/**
 * Variable MU Compressor shop secrets. COPY THIS FILE OUTSIDE THE WEB ROOT as
 * claim-config.php, beside the uploaded site (never inside dist/):
 *
 *   web root   C:\inetpub\variablemu\www\        (the content of dist\)
 *   this file  C:\inetpub\variablemu\claim-config.php
 *
 * It serves both endpoints: the crypto claim (claim.php) and the contact form
 * (contact.php). Never commit the filled-in file.
 *
 * The uid_secret is the same 64 hex characters as in the licence manager's
 * claim.json on Nikkoid's computer; without it, every claim is refused.
 */
return [
    'product'      => 'variablemu',
    'product_name' => 'Variable MU Compressor',

    // 64 random hex characters: openssl rand -hex 32
    'uid_secret'   => 'REPLACE_ME_64_HEX_CHARACTERS',

    // The price table claim.php computes from. **One licence, one person**: no tiers.
    'prices' => [
        'personal' => 49.0,
    ],

    // The addresses the buy page shows. A claim is refused when its address is not
    // the one here, so a tampered page cannot redirect a payment.
    'addresses' => [
        'BTC'  => 'bc1q7z73cr3nwexfycucf7ynl2fmjz2y8dgw8y2zhz',
        'EVM'  => '0x8556326f9eE1827797Ae5bc83848A651d8A02D85',
        'TRON' => 'TACLZpP8bgW3z3MRJ5YtpBiRYfJEqTaix4',
    ],

    'mail' => [
        'to'            => 'nikko@nikkoid.com',          // never shown on the site
        'from'          => 'nikko@nikkoid.com',
        'from_name'     => 'Nikkoid Shop',
        'smtp_host'     => 'nikkoid-com-smtp.dynu.com',
        'smtp_port'     => 587,
        'smtp_security' => 'starttls',                    // 'starttls' (587), 'ssl' (465), '' (25)
        'smtp_user'     => 'nikko@nikkoid.com',
        'smtp_pass'     => 'REPLACE_ME',
    ],
];
