# OHI 대응 조사 — GAUSS-DEV-3 / LANG-4

2026-12-27 기준 [OHI](https://ohi.pat.im/) 페이지와 등록 메타데이터를 대조했다. [주요 등록부](https://ohi.pat.im/keyboard_layouts.js) 15개, [보충 등록부](https://ohi.pat.im/additional_layouts.js) 54개다. 주석이 아닌 push 호출의 type_name만 집계했다. 따라서 연구·시험용 항목도 포함하며, 화면 기본 목록과는 다르다. OHI 구현 또는 데이터 테이블을 배포물에 넣지 않았다.

## 지원 범위
등록 ID 69개 중 다음 14개에 대한 엔진 경로가 있다. 이 수치는 **완전 호환률이 아니다.** 모든 키·확장 부호·옛한글·GUI 검증을 뜻하지 않는다.

|ID|동작과 제한|
|---|---|
|QWERTY, Dvorak, Colemak, Workman|영문 QWERTY 물리 키 위치를 변환. 대소문자와 기호 구별. QWERTZ/AZERTY 기반 키 위치 보정은 별도 미지원.|
|2-KSX5002|dubeolsik 별칭. 현대 음절 11,172자 조합, 자모 삭제, 겹받침 재음절화.|
|3-90, 3-91|초성·종성 분리, 중성 조합, 일부 복합 종성 직입력. 3-91은 받침·숫자·구두점 위치가 다름. 단독 겹받침과 특수 기호 확장의 OHI 동등성 미검증.|
|3-2011, 3-2012|현대 기본 입력의 일부만 검증. 기호·옛한글·확장 제외. 아래 DEV8 참고.|
|3-sun1990|안종혁 순아래 9·0과 기호 키의 홑받침, 아래글자 겹홀소리. 윗글 기호는 검증 제외.|
|3-91_noshift|최종 순아래의 인접 겹초성, 조합용 홀소리, 종성조합글쇠. 동시 키 시간 처리나 기호 확장 미검증.|
|3m-Anmatae|안마태 현대 소문자 3영역 순차 입력 및 영역당 1키 동시 입력. 옛한글·복합 모아치기·Shift 확장 제외.|
|3-P3, Sin3-P2|순차 초성·중성·받침과 기본 갈마들이. 확장 기호·모아주기·아래아·모든 복합 모음 경계 호환은 미검증.|

추가로 OHI 목록 외 cheonjiin, naratgul 두 배열은 원시 숫자 키와 시간 입력을 구분한다. raw push에서 |는 무공백 경계, push_at은 단조 증가 밀리초를 받는다. 천지인 자음과 나랏글 3·6의 같은 키가 600ms 이상 간격이면 새 항목이다. 시각 역행도 분리한다. 두벌식이나 다른 글쇠로 넘어갈 때 이 제한을 두지 않는다. 600ms는 초기 구현값이지 기기별 권장값이 아니다.

## 미지원 ID 55개 (대체 배열로 위장하지 않음)

- 두벌식 (7): 2-KSX5002-y, 2-KPS9256, 2-GJS, 2-HGS_1952, 2-Jang_1953, 2-Bag_Song_1968, 2-Gaon26KM. 옛한글·북한 표준·전신 자판별 별도 검증 필요.
- 타자기 (4): 4t-1969, 3t-Oesol, 4t-1985, 3t-Gong_Munjang. 타자기별 벌 구분과 동작 규칙 필요.
- 세벌식 (23): 3-93-y, 3-sun2014, 3-87, 3-89, 3-891, 3-95, 3-Gaon38A, 3-2011-y, 3-2012-y, 314, 314_gm, 3-2014, 3-2014-y, 3-2015, 3-2015-y, 3-2015M, 3-2015P, 3-2015P-y, 3-P2, 3-D1, 3-D1-y, 3-D2, 3-D2-y.
- 혼합형 (1): 3-18Na. 무시프트, 갈마들이 등 문맥별 글쇠 선택을 단순 표로 대체하지 않는다.
- 신세벌식 (11): Sin3-P2-y, Sin3-1995, Sin3-BGN, Sin3-2003, Sin3-2012, Sin3-2015, Sin3-M, Sin3-P, Sin3-P-y, Sin3-Gongdong, Sin3-Cham. 보조 배열 및 전환 상태 필요.
- 한손 (3): LGG3-OH-R, LGG3-OH-L, LGG3-OH-OHK. 단순 화면 좌우 이동과 다르다.
- 모아치기 (6): 3m-Semoe, 3m-Semoe2014, 3m-Semoe2015, 3m-Semoe2016, 3m-Semoe2017, 3m-test. 동시 누름, 키 해제와 약어 규칙이 필요하다.

-y는 첫가끝 옛한글 조합이 필요하다. 해당 규칙과 키별 대조 자료에 대한 재배포 조건이 확인되기 전에는 미지원으로 둔다. 검증: cargo test --locked --test layouts_ohi 및 cargo test --locked --lib layouts::tests.

## 자료 출처
키 위치 참고: [unim의 공개 키맵](https://github.com/from104/unim/tree/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/docs/references/keymaps) (ko_3bul391, en_dvorak, en_colemak, en_workman). 배열을 해석하고 조합하는 코드 자체는 Gauss의 독립 구현이다. [MIT 고지](https://raw.githubusercontent.com/from104/unim/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/LICENSE)는 배포 패키지에도 유지해야 한다.

```text
MIT License

Copyright (c) 2024-2026 from104

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## DEV4 · 외부 입력 규칙과 독립 대조

이 단계는 DEV4 조사 당시 57개 배열을 추가했다고 주장하지 않는다. 사용자 또는 재배포 허가가 있는 제공자가 작성한 자료를 불러오는 **공통 엔진**을 추가했다. OHI 코드와 원본 키표는 사용하지 않는다. 예시는 직접 만든 시험 배열이며 OHI의 특정 배열이 아니다.

```json
{"id":"demo-old","sequences":[{"keys":"k","output":"ᄀ","after_vowel":"ᆨ"},{"keys":"a","output":"ᅡ"},{"keys":"aa","output":"ᆞ"}],"chords":[{"keys":"ka","output":"가"}]}
```

- LayoutPack::from_json은 256 KiB, 2,048개 규칙으로 제한한다. 중복 규칙·실행 지시·제어 문자·빈 입력 키를 거부한다. keys는 인쇄 가능한 공백 없는 ASCII 1~16개이며 output은 1~128 UTF-8 바이트다.
- 순차 입력은 긴 키를 우선한다. 직전 규칙이 출력한 조합 자모에 따라 after_initial, after_vowel, after_final을 선택한다. 조합 중 ka → 가, kaa → ᄀᆞ처럼 긴 규칙이 앞 규칙을 대체할 수 있으므로 현재 조합 버퍼를 전달한다. [Unicode §3.12](https://www.unicode.org/versions/Unicode16.0.0/core-spec/chapter-3/)의 현대 L/V/T만 음절로 합친다. 그 외는 조합형 자모열을 보존하며 고문헌 결자·렌더링은 검증하지 않았다.
- 모아치기는 키 순서와 중복 keydown을 무시하고 마지막 키 해제 때 한 번 확정한다. 포커스 취소 시 ChordState::cancel을 호출해야 한다. 모아치기 약어 규칙이나 전용 키 자료는 별도 검증이 필요하다.

### 대조 절차
1. 외부 비교자는 최신 [OHI](https://ohi.pat.im/)의 URL, 관찰 시각, 배포판 식별자(또는 제공 파일 해시), 기본 QWERTY 배열과 조합 설정을 revision에 적는다. 각 사례는 빈 입력창에서 시작하여 가상의 테스트 문자열만 입력한다. Shift는 물리 키에 대응하는 ASCII 대문자·기호로 적는다. 모아치기는 chord=true로 기록한다. 출력 문자열은 NFC 등 정규화 없이 그대로 채집한다. Gauss 출력에서 기대값을 만들지 않는다.
2. 독립 채집 데이터를 다음 형태로 로컬 파일에 둔다. 이 예시는 형식 설명용이고 OHI 실측값이 아니다.

```json
{"source":"self","revision":"handwritten","cases":[{"id":"demo-old","keys":"ak","chord":true,"expected":"가"},{"id":"demo-old","keys":"kaa","expected":"ᄀᆞ"}]}
```

3. GAUSS_OHI_EVIDENCE에 관찰 JSON 경로, GAUSS_OHI_PACK에 해당 외부 팩 경로(내장 배열만 시험하면 생략)를 지정해 cargo test --locked --test layouts_oracle을 실행한다. 미지원 ID, 미등록 모아치기, 불일치는 실패한다. 표시되는 숫자 목록은 Unicode 스칼라값이다.
4. 환경 변수가 없을 때는 수작업 기준과 대조기 자체만 검증한다. 최신 OHI 실기 대조·터치 UI·옛한글 글꼴 검증을 통과했다는 뜻이 아니다.

## DEV5 자료 경계와 시간 처리
- [OHI README](https://github.com/pat-al/Online-HanGeul-IME)에는 ohi.js에 대한 GPL 표시가 있다. 이는 keyboard_layouts.js와 additional_layouts.js를 별도 MIT로 재사용할 수 있다는 근거가 아니다. 해당 표는 복사하지 않는다.
- [세모이 원저작자의 저장소](https://github.com/Sinseiki/Semo-e_keyboard)는 CC BY-SA 4.0으로 공개되어 있으므로 본체 MIT 데이터에 편입하지 않는다. 3-D2와 3-P2는 이번 조사에서 별도 허용 라이선스를 확인하지 못했다. 외부 자료는 적절한 권리가 확보된 팩만 이용한다.
- 안마태는 [unim MIT 참조 자판](https://github.com/from104/unim/blob/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/src/keystroke/keymap/ko_3bul_anmatae.json)의 현대 기본 키 위치만 참조하였다. 3-P3와 Sin3-P2는 [공세벌식](https://pat.im/1128)·[신세벌식](https://pat.im/1136)의 설명과 [patim BSD-2-Clause 독립 구현](https://github.com/soomtong/patim/tree/bcc85661abb38df9543999a0e7c6eb11d915c5a1/macOS/Patal/Layouts)의 키 위치를 비교하여 자체 규칙을 작성했다.
- src/runtime.rs의 Session::push가 경과 시간(단조 시계)을 push_at에 전달한다. 이는 앱이 이벤트를 **처리한 시간**이다. 하드웨어 터치 발생 시간이나 이벤트 큐 지연 보정은 확인하지 않았다. tests/layouts_extra.rs는 경계값과 키 표기, 초·중·종성 조합을 검증하며 실기 시험을 대신하지 않는다.

```text
BSD 2-Clause License

Copyright (c) 2025, YoungTaek Joo

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## DEV6 순아래 배열의 근거

- [안종혁 순아래 설명](https://pat.im/1365)의 ㅋ·ㅒ 위치, 기호 키 재배치, ㅗ·ㅜ 단일 위치를 [unim MIT 순아래 자료](https://raw.githubusercontent.com/from104/unim/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/docs/references/keymaps/ko_3bul_noshift.json)와 대조했다. 3-90의 역할 구분을 재사용한다.
- [최종 순아래 설계자 제안](https://text.youknowone.org/post/106848470561/3final-noshift)의 조합 행동을 참고해 기존 최종 엔진 앞에서 인접 초성과 조합키 쌍을 순차 해석한다. 공개 설계 설명을 참고한 독립 코드이며 Gureum XML을 포함하지 않는다.
- [구름 자료 이력](https://github.com/gureum/gureum/commit/789b4ed)은 libhangul 데이터 이동을 명시한다. 프로젝트 일반 라이선스만 보고 XML이 허용적이라고 판단하지 않는다. 3-2011, 3-2012 일반 키 배치 [설명](https://pat.im/938)만으로 확장 배열을 단정하지 않는다.
- tests/layouts_ohi_more.rs의 대표 어절과 구별 사례를 확인한다. 이 두 경로 모두 원본 프로그램 전체 동등성 또는 전체 영문 기호 지원을 뜻하지 않는다.

## DEV8 현대 조합 및 선언형 팩

[3-2011 제안](https://pat.im/855), [3-2012 제안 §3](https://pat.im/938),
[설계 비교](https://pat.im/963)의 글쇠 변경 설명에서 공통 모음, ㅈ과 ㅋ,
ㄼ/ㄺ 구분, 2012 ㄲ 등을 확인하여 자체 3-90 조합기에 적용했다. 배열표나
OHI 파일은 복제하지 않았다. tests/layouts_ohi8.rs에서 거·개·걔·잊·갘·갋·갉·밖을
구분한다. 모든 겹받침, 숫자·기호, 윗글, GUI 선택, 최신 OHI 동등성은 검증하지
않았다. [3-891 설명](https://pat.im/1188)은 3-89와 겹받침을 공유한다는 점만으로
각 키를 확정할 수 없어 해당 ID를 등록하지 않았다.

팩의 선택 필드 fillers=true는 초성 또는 중성이 없는 첫가끝 열에 U+115F/U+1160을
보충한다. 기본은 false다. 실제 U+11A7은 빈 받침과 구분한다. LayoutPack::composer()
사용 시 입력 끝에서 최대 16바이트만 다시 해석하고 삭제는 마지막 규칙만 재평가한다.
키·출력·규칙 경계 메모리와 text() 렌더링은 전체 조합 길이에 비례한다.
기존 일괄 compose 경로와 CLI는 그대로이며 GUI 성능 수치가 아니다.

gauss-kbd-dev 디버그 빌드, 2,048바이트 접두사와 소형 시험 팩, 100회 편집 단일 표본:
전체 조합 690.77ms, 증분 입력·출력·삭제 47.12ms. 재측정:
cargo test --locked --test layouts_ohi8 measure_edits -- --ignored --nocapture
