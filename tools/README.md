# tools

## Vocabulary deck

`data/vocab.json` is the HSK 3.0 (2025 syllabus) deck for levels 1–9. It is
generated from the 2025 vocabulary list, the recognition-character list, and
CC-CEDICT:

```sh
python tools/build_hsk30_chars.py \
  --words-csv /tmp/hsk30-2025.csv \
  --chars-tsv /tmp/hanzi_recognition.tsv

python tools/build_hsk30_vocab.py \
  --words-csv /tmp/hsk30-2025.csv \
  --cedict /tmp/cedict.txt \
  --levels 1-7
```

Download the sources with:

```sh
curl -L -o /tmp/hsk30-2025.csv \
  https://raw.githubusercontent.com/bezlant/hsk-3-vocabulary/main/hsk-3.0-vocabulary.csv
curl -L -o /tmp/hanzi_recognition.tsv \
  https://raw.githubusercontent.com/chelsea6502/hsk-2025-data/master/hanzi_recognition.tsv
curl -L -o /tmp/cedict.txt.gz \
  https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz
gzip -dc /tmp/cedict.txt.gz > /tmp/cedict.txt
```

- 3,088 recognition characters (levels 1–9)
- 9,395 multi-character words (levels 1–9, first occurrence per word)
- 12,483 entries in 16 groups: characters/words per level plus two combined groups
- Single-character words are already covered by the character groups, so they
  are not duplicated in the word groups
- Character readings are generated into `tools/hsk30-2025-chars.txt`; the
  hand-checked 2021 table `tools/hsk30-curated-chars.txt` supplies the readings
  for the characters it covers
- Existing entries are reused from `data/vocab.json` by simplified form, so
  editing the deck keeps their IDs, pinyin and glosses. Pass a missing
  `--previous` path to regenerate every entry from the sources; any new IDs
  are generated from pinyin

English glosses come from CC-CEDICT (`data/LICENSE-CC-CEDICT`) and the cleaned
2025 vocabulary list (`data/LICENSE-HSK-2025`). Custom groups and mastery live
in SQLite, not in `data/vocab.json`, so regenerating the deck never touches
them; IDs are reused by simplified form.

The 2025 advanced band (7–9) is stored internally as level 7, so the build
command uses `--levels 1-7`; group and combined-group labels still display
“7–9” and “Levels 1–9”. The table contains all 3,088 recognition characters.

There is no audio or TTS pipeline in the repository; the deck is text-only.

## Strokes

`fetch_stroke_data.py` downloads stroke JSON for every simplified character in
`data/vocab.json` from hanzi-writer-data, storing it under `data/strokes/` by
Unicode code point. It writes the attribution note as well.

## Icons

`render_icons.sh` regenerates the PNG icon fallbacks from
`data/icons/hicolor/scalable/apps/io.github.horooka.hanzi.svg` using
`rsvg-convert`. The PNGs matter on systems without a gdk-pixbuf SVG loader.

## Handwriting search

`data/handwriting/ppocrv6_tiny.onnx` is the PP-OCRv6 tiny recognition model
used by **Draw** handwriting search, with its `inference.yml` dictionary
alongside it. The model is Apache-2.0; see `data/LICENSE-PP-OCR`.

Handwriting search uses the `pure-onnx-ocr` crate (tract-based, no native
runtime) and preprocesses the drawn strokes into a 48 px-high image. The model
is loaded lazily on the first recognition, so the first result is slower than
subsequent ones.
