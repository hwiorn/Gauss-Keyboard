# Japanese offline candidates

Source: [MeCab-IPADIC 2.7.0-20070801+main, Debian source archive](https://deb.debian.org/debian/pool/main/m/mecab-ipadic/mecab-ipadic_2.7.0-20070801+main.orig.tar.gz).
The original dictionary's COPYING governs this modified data, not the MIT
license of Gauss code. Include [LICENSE](LICENSE) byte-for-byte alongside
every source and binary redistribution (also when embedded): it retains
the NAIST notice and ICOT Section 3 NO WARRANTY. It ends in non-UTF-8
bytes. No Mozc assets, MeCab engine or additional dictionary are used.

Each LF-terminated UTF-8 row contains hiragana reading, surface, unsigned
cost separated by tabs. No header. Ordered by reading, numeric cost then
surface. For 63,738 readings, at most eight alternatives each, 100,000
rows total. No network required for normal use or tests.

The generator converts selected EUC-JP CSV readings from katakana, keeps
kanji-bearing forms and adds Gauss-authored phrases and preferences.
It uses minimum adjusted unigram cost per pair (negative costs floored
at zero, +1000 base, +3000 place names, +2000 inflections), then keeps
the lowest costs first. Preferences cost 100 or 200. This is neither a
measured frequency ranking nor a full grammatical language model.

From repository root, using Python 3:

```sh
curl -fL 'https://deb.debian.org/debian/pool/main/m/mecab-ipadic/mecab-ipadic_2.7.0-20070801+main.orig.tar.gz' -o ipadic.tar.gz
python3 scripts/build-ja-lexicon.py ipadic.tar.gz
python3 tests/ja_lex_test.py
```

SHA-256:

- ipadic.tar.gz: b62f527d881c504576baed9c6ef6561554658b175ce6ae0096a60307e49e3523
- LICENSE: fca02d9adb601d101eccdf3131119abfff2d9c825ef5c759d7a89ebbaa972099
- readings.tsv: 6ba958dc4d9d519fcf9d319933ecdaa5fa8f04a0ef6a0f8c27ce7467b01a7e78
