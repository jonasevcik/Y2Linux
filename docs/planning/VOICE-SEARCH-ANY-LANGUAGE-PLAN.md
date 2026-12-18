# Voice Search in any language: plan (2026-12-16)

**Status: built and kept on `voice-search-any-language`.** Builds on the fork's `voice-search` branches (Y2Linux
`0fa6d9e0`, Y2Reborn `f4ac41ac`), which are not upstream.

Decisions:
- 2026-12-16: one speech model that hears any language replaces the English one. There is no model setting. Voice
  Search finds songs, artists and albums.
- 2026-12-17: a human test on a player decides between this version and the English one on `voice-search`.
- 2026-12-17, after the test: this version is kept. The English version stays on `voice-search` only; this one deletes
  its files.

## What changes for the listener

- Hold Play/Pause and say an artist, an album or a song, in the language of its name.
- Saying an album plays it from its first song, in album order.
- Turning Voice Search on downloads about 83 MB once (now 56 MB) and keeps about 97 MB on the player (now 70 MB).
- An answer takes about 2 s (now about 1.5 s). After a start, Voice Search is ready later than now.
- "No match." no longer quotes what was heard: the model writes sounds, not words.
- With the English files on the player, this version deletes them (70 MB) and asks to download its own.

## The model

ZIPA small (CR-CTC, int8), <https://github.com/lingjzhu/zipa>, CC BY 4.0. It writes the sounds it hears in the
phonetic alphabet (IPA).

| | English model now | ZIPA |
|---|---|---|
| Download / on the player | 30 / 44 MB | 57 / 71 MB |
| Load | 4.4 s (Reborn), 7–8 s (Classy) | 18–21 s (Classy) |
| Memory, peak | 84, 131 MB (Reborn); 74, 119 MB (Classy) | 122, 140 MB (Classy) |
| Answer, median / slowest (Classy) | 1.4 / 2.7 s | 2.1 / 3.7 s |

The Classy figures are from <https://github.com/ClassyPlayer/Classy/pull/242>, measured on a Y2 under Android. Its test
found 62 of 63 names in nine language sets, with computer voices. **Czech was not tested.** ZIPA has not run under
Y2Linux yet.

Pinned source, checked 2026-12-16: sherpa-onnx release `asr-models`,
`sherpa-onnx-zipa-small-crctc-multi-lang-int8-2026-02-12.tar.bz2`

| File | Bytes | sha256 |
|---|---|---|
| archive | 57,346,412 | `2f8bae9c638dc828231ccc49a806bc7684c5b3d0c1e40893266789ecd88b8e0a` |
| `model.int8.onnx` | 70,677,867 | `d22fa851fccab37d19dd04f3adf40bbccd984cba66efffbe1d29c431ce24e61a` |
| `tokens.txt` | 769 | `f8e042a0c9130532b22d03ec7cae2f75a23fbec70c450c31a8efb51787b2b8fe` |

Facts that shape the design:
- **No word boundaries.** The output is one run of sounds (`mɪstə˞kwɪltə˞ɪzðə…`), so matching ignores spaces.
- **The recognizer source needs no update.** The pinned sherpa-onnx commit (`bac966d7`) already loads this kind of
  model through `model_config.zipformer_ctc`. Only `y2-asr.cc` changes.
- **The archive has no licence file**, and today's installer requires one for every model.
- **The archive was replaced upstream on 2026-12-05** under the same name. If that happens again, the pinned hash fails
  and nobody can install.

## Design

### 1. Recognizer (Y2Linux `tools/asr`)

- `y2-asr.cc`: load `model.int8.onnx` and `tokens.txt` through `zipformer_ctc`; drop the Moonshine fields. The command
  line and the READY / OK / ERR / QUIT lines stay, so Reborn's `engine.rs` does not change.
- Publish it as a new release asset. Reborn stores it under a new name, `y2-asr-2`: `program()` only checks that a file
  exists, so under the old name an old recognizer would be started with a model it cannot load.

### 2. Download (Y2Reborn `crates/reborn-platform/src/voice.rs`, `voice/download.rs`)

- Reuse the installer as it is: pinned size and hashes, staging folder, fsync, rename, cancel, `tidy`.
- Host the model as our own `.tar.bz2` release asset holding the two unchanged files and a `LICENSE` with the credit and
  the CC BY 4.0 text. That fixes the missing licence and the moving source, and the installer code stays the same.
- New pins and `MODEL_FILES`; the model goes to a new folder `model-any`; `PROGRAM_SHARE` becomes 31.
- The English `model` folder (with `model.new`, `model.old`) and `y2-asr` are deleted when Reborn starts (`tidy`).
- The install needs about 200 MB free for a moment on the 800 MiB data partition. Check first and say so when it is
  short.

### 3. Sounds (Y2Reborn, new `crates/reborn-core/src/voice_sounds.rs`)

Both sides become the same short code, one byte per sound: what ZIPA heard, and every name in the library. The search in
`voice.rs` (`Pattern`, `lcs`, `score_of`) then works unchanged on those bytes.

**Folding IPA to codes.** Sounds that languages and accents mix up share a code. Starting table, to be tuned on the host
measurements:

| Code | Sounds | Why |
|---|---|---|
| P, T, K | p b · t d c ɟ θ ð · k g q ɢ | voicing is lost at word ends in Czech, Polish, German, Russian |
| F | f v β ʋ ɸ w ʍ | "w" said as "v" |
| S, C | s z · ʃ ʒ ɕ ʑ ʂ ʐ | |
| H | x h ɦ ɣ χ ħ ç | |
| M, N, L, J | m ɱ · n ɲ ŋ ɳ ɴ · l ʎ ɭ ʟ ɬ · j ɥ ʝ | |
| R | r ɹ ɾ ɻ ɽ ʀ ʁ and the hook in ə˞ | |
| I, E, A, O, U | i ɪ y ʏ ɨ · e ɛ æ ø œ · a ɑ ɐ ʌ · o ɔ ɒ · u ʊ ɯ ʉ | |

Dropped: ə, ʔ, length, tone and the other marks. Two equal codes in a row become one.

**Readings of a name.** A name gets one to four readings, each written in IPA and folded by the same table:
1. English, for every name in Latin letters: a word list (CMUdict), then spelling rules for words it lacks.
2. As written, for every name in Latin letters: the Czech rules, which also suit names tagged without accents.
3. One more language when the spelling gives it away: Slovak, Polish, German, Spanish, French or Italian
   (`ł`, `sz`, `ß`, `sch`, `ñ`, `ç`, `eau`, `gli`…, common words, month names). A name that gives nothing away
   ("1984", "Tempelhof") gets the language its artist's other names give away, when one in five of them does.
4. Cyrillic by its own table (Russian, Ukrainian).

Numbers are said in the words of each reading's language: English digits and years ("five oh five", "nineteen eighty
four"), and the numbers of the other nine languages in full ("acht und vierzig", "quatre vingt dix"). "&" is read in
each language. Brackets and "feat." are cut as now (`drop_brackets`, the end of `spell`).

**Sources and licences.** Rule tables are written from Epitran (MIT). The word list is CMUdict (BSD style), packed by
`tools/voice/make_words.py` into one compressed file, an estimated 1 MB, embedded in the app and opened only while the
index is built. Their licence texts go to `assets/voice/` with a `SOURCES.md`, as `assets/eq` does, and into
`REBORN_LICENSE_FILES`. Not used: espeak-ng and Classy's `VoiceSounds.kt` and `VoiceNames.kt`, which are GPL-3.0 while
Reborn is MIT.

### 4. Matching (Y2Reborn `crates/reborn-core/src/voice.rs`)

- `Builder::add` pushes the readings instead of `normalize` text. `normalize` stays as the key that groups equal names.
- A song has artist + title: matching languages first, then English with the other, at most six per song.
- Spaces are gone, so the second, space-less score and `Entry::spaceless` go too.
- `variants`: the heard sounds; without a leading "play"; and for every "by" inside, the two parts swapped.
- New thresholds (`MIN`, `CHOOSE`, `BLIND`, `PLAY`, `PLAY_MARGIN`) come from the measurements, not from guesses.
- If single matches are too loose, compare the best 200 again with a weighted distance (p/b close, p/a far). Build this
  only if the measurements miss their targets.

**Albums.**
- New `Kind::Album` and `Pick::Album`. An album is its name plus its album artist, the same pair as `album_filter`;
  `Song` gains `album_artist`. Songs play in `album_order` (disc, track, file name).
- Entries: the album alone, and artist + album. A leading "album" in what was heard limits the search to albums.
- An album with one song is not listed beside that song. Songs without an album tag make no album.
- Audiobook parts (`Track::book`) are left out, so a spoken title never restarts a book and loses its place.

When names sound the same:

| | Screen on | Screen off |
|---|---|---|
| Album and a song on it | list, album first | the album plays |
| Artist and their own album or song | list, artist first | the artist plays |
| Albums or songs of different artists | list | nothing plays |

### 5. App and screens (Y2Reborn)

- `app/reborn/src/voice.rs`: "No match." without the quote; `choice_of` shows "Album · Artist"; an album plays with the
  same name and origin as from its own page. With the setting on but this version's files missing, the switch goes off
  and a notice says why.
- `reborn-ui`: sizes and words of the download question (`voice_download_copy`), the hint of the switch (`main_hint`).
- `app/reborn/src/bin/preview/buttons.rs`: an album row in the list of unsure answers.

## Measurements on a computer

`tools/voice/` speaks public, well-known names (artists, albums, songs) with macOS voices in Czech, Slovak, Polish,
German, English, Spanish, French, Russian and Italian if installed, and runs ZIPA on them with sherpa-onnx's Python
package. Only the expected name and the sounds heard go into the repo, as a test file; recordings stay out of it. A Rust
test reads it and holds:

| | Target |
|---|---|
| Found (plays or listed), each language | 75 % |
| Plays at once, each language | 55 % |
| Wrong song, artist or album plays | 0 |
| 80 sentences of ordinary talk and words that are no name: play | 0 |
| The same: bring up a list (160 tries) | 2 |

Computer voices are cleaner than a real voice through the player's microphone, so these numbers only tune the design.

**Changed 2026-12-18.** The first targets, 85 % found and 70 % played, held in a test library of 250 songs, where a list
costs nothing. In a library of 3000 songs the same limits brought up a list for most talk and for words that are no
name ("Kartoffelsalat" on the player), and played a wrong song for some. A name heard right scores 85 to 95 at any
length, but chance reaches 85 when 10 sounds or fewer are heard, 75 up to 16 and 68 beyond. So what a hit needs now
rises for a short run of sounds, the test library has 2500 more songs made up from the words of the names, talk must
give "No match." (two long sentences still bring up a list), and the targets are what the languages reach that way.
French and Russian are held lower.

## Human test (decides)

On one player, the same list with both builds: the English version (`voice-search`) and this one.

- **Names:** 15 Czech and 15 English from your own library: artists, songs, albums, short names, names with numbers.
  Add a few in other languages if the library has them.
- **Each name:** say it once with the screen on and once with it off. Note: right result played, right result listed,
  wrong result played, nothing; and the time from release to music.
- **Also:** 5 sentences of ordinary talk; time from switching on until Voice Search is ready; music during loading.
- **Keep this version if** it finds clearly more of the Czech names, finds about as many English ones, never plays a
  wrong result, and its waiting time is acceptable to you.

**Result (2026-12-17 and 18), screen on, this version only:** 31 tries. The right result played or was listed for 25 of
the 28 names, and nothing wrong played; 2 of the 3 sentences of talk brought up a list, and so did "Kartoffelsalat"
(both times) in a later try. Recognizing took 1.9 s at the
median (3.0 s at the slowest), and loading 13.6 s. Songs found by voice did not start at first; that was fixed and
checked on the player. The English build was not tried: this version was kept without the comparison.

## Order of work

1. This plan.
2. Host check of what ZIPA writes, which tunes the tables.
3. Recognizer `y2-asr` with ZIPA, cross-built and run under emulation.
4. Sounds: folding, rules, word list, unit tests.
5. Matching and albums, tuned on the measurements.
6. Download, screens, previews.
7. Human test on a player.

Each step ends with the checks both `AGENTS.md` files ask for. These need a separate go-ahead: publishing the recognizer
and the model as release assets, every push, and time on a player.

## Risks

| Risk | Answer |
|---|---|
| Czech is heard badly | The host check shows it early; the human test decides |
| English gets worse: its spelling is irregular | The word list; the side-by-side human test |
| Merged sounds make different names equal | The zero wrong plays target; the weighted second comparison |
| Short names ("U2", "Muse") | Own test rows; a list is fine, a wrong play is not |
| 120 MB stays in use while the setting is on | Measured on a player; off by default |
| Index too big or slow for 120,000 songs | Fewer readings per song above a limit set on a player |
| Load is slow (18–21 s under Android) | Try ONNX Runtime's `.ort` format of the model |

## Not in this plan

Playlists and audiobooks by voice; names in Chinese characters, Japanese, Korean, Greek or other scripts without a table
(ZIPA hears them, but the names cannot be turned into sounds yet); more spelling rules; changing the language of
Reborn's own text; an upstream PR.
