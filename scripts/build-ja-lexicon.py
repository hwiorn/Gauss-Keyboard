"""Build the offline Japanese candidate table from a pinned IPADIC archive."""
import argparse
import csv
import hashlib
import io
from pathlib import Path
import re
import tarfile

SHA256 = "b62f527d881c504576baed9c6ef6561554658b175ce6ae0096a60307e49e3523"
ROOT = "mecab-ipadic-2.7.0-20070801/"
SOURCES = {"Adj", "Adverb", "Noun", "Noun.adjv", "Noun.adverbal", "Noun.verbal",
           "Noun.place", "Noun.demonst", "Verb", "Interjection", "Conjunction"}
# Gauss preferences and complete phrases; independent of IPADIC's unigram cost.
PREFERRED = """
にほん 日本
にっぽん 日本
にほんご 日本語
きょう 今日
あした 明日
あさって 明後日
きのう 昨日
いま 今
とうきょう 東京
とうきょうと 東京都
とうきょうえき 東京駅
おおさか 大阪
きょうと 京都
かんじ 漢字
へんかん 変換
にゅうりょく 入力
おんせいにゅうりょく 音声入力
こうせい 校正
せってい 設定
けんさく 検索
ほぞん 保存
かいはつ 開発
かいぎ 会議
がっこう 学校
がくせい 学生
せんせい 先生
わたし 私
わたしは 私は
てんき 天気
はし 橋
たべる 食べる
いく 行く
みる 見る
かく 書く
よむ 読む
おはようございます おはようございます
こんにちは こんにちは
こんばんは こんばんは
ありがとうございます ありがとうございます
ありがとうございました ありがとうございました
おつかれさまです お疲れ様です
おねがいします お願いします
よろしくおねがいします よろしくお願いします
よろしくおねがいいたします よろしくお願いいたします
おせわになっております お世話になっております
もうしわけありません 申し訳ありません
だいじょうぶです 大丈夫です
わかりました 分かりました
しつれいします 失礼します
きょうは 今日は
きょうはいいてんきです 今日はいい天気です
にほんごにゅうりょく 日本語入力
にほんごをにゅうりょくする 日本語を入力する
"""


def generate(archive):
    words = {tuple(line.split()): 100 for line in PREFERRED.strip().splitlines()}
    words["かんじ", "感じ"] = 200
    for member in archive:
        if member.name == ROOT + "COPYING":
            notice = archive.extractfile(member).read()
        if not member.name.startswith(ROOT) or not member.name.endswith(".csv"):
            continue
        source = member.name[len(ROOT):-4]
        if source not in SOURCES:
            continue
        with io.TextIOWrapper(archive.extractfile(member), encoding="euc_jp") as text:
            for row in csv.reader(text):
                surface = row[0]
                if not re.fullmatch("[一-龯々ぁ-ゖァ-ヺー]{1,32}", surface):
                    continue
                if not re.search("[一-龯]", surface):
                    continue
                reading = "".join(chr(ord(c) - 96) if "ァ" <= c <= "ヶ" else c
                                  for c in row[-2])
                if not re.fullmatch("[ぁ-ゖー]{1,24}", reading):
                    continue
                penalty = 3000 if source == "Noun.place" else 0
                if source in {"Verb", "Adj"} and surface != row[-3]:
                    penalty += 2000
                cost = 1000 + max(0, int(row[3])) + penalty
                key = reading, surface
                words[key] = min(cost, words.get(key, 65535))
    counts = {}
    result = []
    for cost, reading, surface in sorted((v, *k) for k, v in words.items()):
        if counts.get(reading, 0) >= 8:
            continue
        counts[reading] = counts.get(reading, 0) + 1
        result.append((reading, cost, surface))
        if len(result) == 100000:
            break
    return notice, "".join(f"{r}\t{s}\t{c}\n" for r, c, s in sorted(result)).encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--out-dir", type=Path,
                        default=Path(__file__).resolve().parents[1] / "data/lexicons/ja")
    args = parser.parse_args()
    data = args.archive.read_bytes()
    if hashlib.sha256(data).hexdigest() != SHA256:
        parser.error("IPADIC SHA-256 mismatch")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        notice, table = generate(archive)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / "LICENSE").write_bytes(notice)
    (args.out_dir / "readings.tsv").write_bytes(table)


if __name__ == "__main__":
    main()
