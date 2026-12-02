Put the FULL MIXES for the "hear it" page in this folder, then run:

    python scripts/render_audio.py

One file per mix: wav, flac, aif, mp3, m4a or ogg. Anything ffmpeg reads is fine.

Describe them in mixes.json — one entry per file:

    {
      "mixes": [
        {
          "file": "rock-master.wav",
          "slug": "rock",                 <- file names on the site
          "name": "Rock",                 <- shown on the card
          "tag": "band",
          "note": "One line about the mix and what to listen for.",
          "settings": {
            "input_db": 3,                <- drive into the unit, dB
            "compression": 0.6,           <- 0..1, the Compression knob
            "attack_ms": 50,
            "recovery_ms": 600,
            "mode": "compress",           <- or "limit"
            "model": 0,                   <- 0 6386U, 1 6BA6, 2 6BC8, 3 6K7, 4 6SK7
            "link": 1.0,                  <- below 0.5 renders unlinked
            "sc_hp": true
          }
        }
      ]
    }

If mixes.json is absent, the script writes a starter one from the files it finds.

The renders go to website/assets/audio/ and are read by website/build.py, which builds
hear.html and hears every card from them. Use FULL MIXES: a mastering compressor is
judged on finished material, not on one instrument.

Keep each excerpt around 20-40 s; the page streams both takes, so a minute of audio is
about 3 MB in mp3.
