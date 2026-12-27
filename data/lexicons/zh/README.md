# Chinese lookup tables

Gauss-created phrase seeds (phrases.tsv, project MIT) plus derived Unicode data.
Unicode 17.0.0 Unihan © 2025 Unicode, Inc. Retain LICENSE.txt (Unicode-3.0,
https://www.unicode.org/license.txt) when distributing derived tables/binaries.
Field semantics: https://www.unicode.org/reports/tr38/

From repository root with Python 3.12, place the archive outside the repository:

    curl -fSL https://www.unicode.org/Public/17.0.0/ucd/Unihan.zip -o /tmp/Unihan.zip
    python3 scripts/build-zh.py /tmp/Unihan.zip
    python3 -B tests/zh_lex.py

SHA-256:

    f7a48b2b545acfaa77b2d607ae28747404ce02baefee16396c5d2d7a8ef34b5e  Unihan.zip
    e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96  LICENSE.txt
    fd874a8dd80e9ebfb14afc38f538c0a917e70f1f62c1ce25c5afb4f1f4aaa804  phrases.tsv
    aa034b70481b20eec52fc31d997016b8492a7d91b1ad73b21d92ef4801a600f1  pinyin.tsv
    c8b78b8581fffc6bc4ff64e2ec0d8fe005bd85955bce302d4d5d75dd6c972f70  chewing.tsv

Each generated line: key, candidate, integer weight separated by tabs, UTF-8
without headers. Ordered by key, descending weight, then candidate. Pinyin
(32,866 rows / 2,017 keys) uses lowercase v for ü. Chewing (37,688 rows / 2,021
keys) uses Bopomofo, not Latin key positions. Both include untoned and fully toned
forms. Each tone follows its syllable: 1–4 for lexical tones and 5 for
neutral/unmarked. For example, nǐ hǎo and ㄋㄧˇㄏㄠˇ map to ni3hao3 and
ㄋㄧ3ㄏㄠ3. No spaces in lookup keys. No mixed-tone or automatic sandhi keys.

Only U+4E00–9FFF with kMandarin from Unihan_Readings.txt; first preferred
reading for mainland, last for Taiwan. For each target script, omit characters
with a corresponding kSimplifiedVariant or kTraditionalVariant list in
Unihan_Variants.txt that does not include the character itself. This heuristic
is not full script conversion. Weight = max kHanyuPinlu count across readings
and simplified variants plus one, capped at 59000; absent counts yield one.
Not a Taiwan-specific frequency model. Syllabic m/ng/hm omitted from Bopomofo.

125 manually authored phrase rows (spaced syllables, simplified, traditional,
priority); duplicate outputs collapse to the highest priority. These include
whole expressions (你好世界, 中文输入法) and selected alternate readings, not exhaustive polyphony, segmentation, contextual
ranking, fuzzy matching or a general-purpose word dictionary.
