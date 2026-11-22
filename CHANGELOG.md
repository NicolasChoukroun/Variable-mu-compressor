# Variable MU Compressor changelog

- **0.1.8 build 2** (2026-11-22, Windows): VST3 + CLAP + Standalone + installer built and staged.

## [Unreleased]

### Shop, licence and site (2026-11-22)

- **$49, one licence, one person.** The buy page, the panel's reminder and the licence
  manager all price it from one figure; a crypto claim is checked against the manager's
  table before anything is issued.
- **Crypto checkout**: nine coins and networks, the live rate from CoinGecko, a QR for the
  transfer, and a claim that `claim.php` mints and e-mails to Nikkoid with a UID the
  licence manager re-mints and verifies.
- **The reminder** appears every ten minutes in an unregistered copy and mutes the output
  while it is on screen; registering stops it. The registration box is behind the
  *Unregistered* legend at the top right of the panel.
- **The update notice** reads `version.js` once per session and offers the download page
  when a newer version is published.
- **A contact page** with the form sent by SMTP from the site itself, and a changelog page
  written from this file.
- The application icon is the artwork the site uses; the site carries the full social
  metatags and a 1200x630 preview picture.
- The panel opens at 1040x620 and scales the whole plate to fit any window, keeping its
  proportions.
- No AU is offered anywhere: the site, the README and the packages list VST3 and CLAP
  only.

## 0.1.0

- Stereo vari-mu compressor: VST3 and CLAP on Windows, macOS and Linux, and a standalone
  application on all three.
- Five valve models: 6386U, 6BA6, 6BC8, 6K7, 6SK7.
- Feedback detector with an explicit blend to the input, so the ratio climbs with drive
  and Limit mode reaches a limiter's firmness without a ratio control existing anywhere.
- Program-dependent release: deeper and longer compression recovers more slowly.
- Push-pull valve curve, odd-harmonic dominant, anti-aliased with first-order ADAA.
- Link, a 100 Hz side-chain high-pass, and a true-bypass power switch.
- Two gain-reduction meters, one per channel.
- The panel is one TypeScript page, drawn by both the plug-in editor and the app.
