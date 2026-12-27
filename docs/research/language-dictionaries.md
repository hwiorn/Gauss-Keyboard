# DEV7 언어별 사전과 변환 자료 — 내부 검증 메모

기준: 2026-12-27 개발 노드의 통합 전 작업 트리. [기존 예문 팩](language-coverage.md)의 수치와 새 어휘 표를 혼동하지 않는다. 43은 언어 개수가 아니라 입력 ID 개수다. en/en@dv, fr/fr-ch는 배열 변형을 포함하며 pinyin과 chewing은 중국어 입력 방식 두 가지다. 표 존재는 언어별 정확도 합격을 뜻하지 않는다.

## 출처와 변환

- [CLDR 48.0.0](https://github.com/unicode-org/cldr-json/releases/tag/48.0.0): [매핑·해시](../../data/lexicons/cldr/SOURCES.json) 기준 43개 ID의 문자 주제어·날짜·단위·지역명 등이다. UTF-8 NFC 소문자와 양의 정수 가중치를 탭으로 구분한다. 자연 발화 빈도나 완전한 어휘 목록은 아니다.
- [Tatoeba](https://tatoeba.org/en/downloads): 2026-12-26 내보내기, 27일 수집. [처리 기록](../../data/lexicons/common/NOTICE.md)과 [입력 해시·저작자](../../data/lexicons/common/sources.json)를 보존한다. en, en@dv, fr, fr-ch, fi, be, ru는 CC0 1.0, 나머지는 CC BY 2.0 France다. 원본 순서로 최대 3만 적격 문장에서 단어가 나타난 문장 수를 세고 빈도 3 이상 상위 최대 2,048개를 남긴다. 43개 TSV 합계 **79,779행**은 중복 제거된 전체 고유어 수가 아니다. 가입자 입력 이력에서 추출하지 않았다.
- 한국어는 대략 어절 단위이며 일본어·중국어·태국어 분절은 ICU 74에 의존한다. 중국어 간번체 변환은 지역별 실제 말뭉치와 다르다. 번역 예문·인명 편향과 희귀어 누락이 남고 gd·bs는 500개 미만이다.
- [일본어](../../data/lexicons/ja/README.md): MeCab-IPADIC 2.7.0-20070801+main 및 [Google Mozc OSS](https://github.com/google/mozc) (`83e3c2bc7dd937cdfaeefc12dffce68a1e4a58bb`, BSD-3-Clause + IPAdic + Okinawa Dictionary, 순수 평문 `src/data/dictionary_oss/dictionary00..09.txt`만 사용·C++ 코드 미포함) 유래 읽기·표기·비용 TSV. 최대 8후보, 10만 행(가타카나·현대 복합어 포함). 낮은 비용이 우선이며 원본 NAIST/ICOT 고지([LICENSE](../../data/lexicons/ja/LICENSE))와 Mozc 고지([MOZC_LICENSE](../../data/lexicons/ja/MOZC_LICENSE), [MOZC_README.txt](../../data/lexicons/ja/MOZC_README.txt))를 유지한다.
- [AOSP LatinIME](https://android.googlesource.com/platform/packages/inputmethods/LatinIME) (`127336e9f29d69607eab55982324b210279ae8c5`, Apache-2.0, 순수 단어 목록 및 XML 레이아웃만 사용·C++/JNI 코드 미포함):
  - 단어 목록([SOURCES.json](../../data/lexicons/aosp-latinime/SOURCES.json), [NOTICE](../../data/lexicons/aosp-latinime/NOTICE)): 26개 `*_wordlist.combined.gz`를 정규화·비속어/오류 필터링 후 25개 Gauss 로케일(로케일당 최대 15,000단어, 총 375,000행)로 변환하여 내장 사전에 병합한다.
  - XML 레이아웃·장누름([layouts.json](../../data/layouts/aosp/layouts.json), [SOURCES.json](../../data/layouts/aosp/SOURCES.json)): `java/res/xml`의 `<merge>`/`<include>` 및 `tools/make-keyboard-text/res`의 `moreKeys`를 해석해 39개 로케일(309개 `moreKeys` 항목)의 순수 선언형 JSON으로 변환하고 Rust(`src/layouts/aosp.rs`)에서 `LayoutPack`/`PackComposer`로 로드한다.
- [중국어](../../data/lexicons/zh/README.md): Unicode 17.0.0 Unihan 자료와 프로젝트 구문 시드를 이용한다. CLDR 및 Unihan의 Unicode-3.0과 프로젝트 코드 MIT를 구분한다. 일본어·병음·주음 변환은 일반 추천 어휘와 별도 경로다.

## 읽기·쓰기 경계

[사전 로더](../../src/dictionary.rs)의 builtin은 ID별 CLDR 가중치와 common 빈도를 포화 덧셈한다. load_active는 사용자 표를 우선하며 파일이 없을 때만 내장 표로 돌아간다. 손상을 부재로 간주하지 않는다. [저장소](../../src/dictionary/store.rs)의 merge는 기존 **사용자 표**와 새 표의 중복 단어에 최댓값을 취한다. 내장 표까지 자동으로 합치는 작업은 아니다.

입력은 UTF-8, 최대 32 MiB·50만 레코드·행당 1,024바이트다. TXT 한 단어는 가중치 1, TSV는 양의 u32, DIC는 표제어와 개수 확인 수준이며 슬래시 이후 문법 플래그로 어형을 생성하지 않는다. 합성 시험에서는 같은 표의 café와 café에 각각 7과 9를 주면 정규화 후 9가 남는다. 공개 데이터 재생성에 개인 사전·음성·입력 기록을 사용하지 않는다. 로컬 사전과 개인 학습 기록은 별개다. 유효하지 않은 대상이나 민감 필드에서의 학습 차단은 실기 검증이 별도로 필요하다.

[CLI 진입점](../../src/main.rs)과 [하위 명령](../../src/cli.rs): --languages는 ID 조회, --compose --language ID KEYS는 호출 단위 선택이다. --dictionary list는 사용자 사전만 열거한다. query en ca는 활성 표, --starter 추가 시 내장 표를 조회한다. import는 기존 표 충돌 시 명시적인 --replace가 필요하며 merge와 구별한다. delete에는 --confirm이 필요하다. 이 명령을 시스템 기본 언어 변경으로 해석하지 않는다.

[설정 GUI](../../src/desktop/prefs.rs)의 언어 토글과 Language 선택, Local dictionary의 상태·생성·병합·교체·삭제 요청은 별개다. 파일 선택과 확인을 구분하고 처리 사이에 대상 언어가 바뀌면 재선택한다. GUI 흐름은 소스 기준이며 모든 ID의 실기 성공 판정이 아니다.

## 재현과 증거 수준

1. 격리한 작업 복사본에서 원본 해시를 먼저 확인한다. 주간 배포 URL의 새 파일이 같은 내용임을 가정하지 않는다. 원문은 저장소 밖의 제한된 캐시에만 둔다.
2. Ubuntu 24.04, Python 3.12, ICU 74에서 `python3 -B scripts/common_lex.py CACHE OUT`으로 생성하고 모든 TSV와 sources.json을 바이트 단위로 대조한다. **최신 common 재생성 이후 독립적인 원문 빈도 재계산은 미확인**이다. 동일 생성기로 다시 만든 43개 TSV와 sources.json은 담당자 대조 결과 바이트 단위로 일치했다. 독립 검산과는 별개다.
3. `python3 scripts/build-cldr-lexicons.py --cache DIR --check`로 고정 캐시를 대조한다. 일본어·중국어는 각 README의 아카이브 해시와 생성 절차를 따른다. `python3 -I packaging/lexicon-notices.py`는 배포 고지 및 무결성 검사이며 품질 평가는 아니다.
4. 회귀 근거: [공통 빈도](../../tests/common_lex.py), [CLDR](../../tests/cldr_lexicons.py), [일본어](../../tests/ja_lex_test.py), [중국어](../../tests/zh_lex.py), [CLI](../../tests/cli_languages.rs), [변환](../../tests/conversion_ime.rs), [전체 ID](../../tests/locale_acceptance.rs), [순위](../../tests/ranking.rs). 외부 검증셋의 언어별 정확도·실제 화면 지연·채널 등록은 이 문서가 증명하지 않는다.
