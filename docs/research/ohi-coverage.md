# OHI 대응 조사 — GAUSS-DEV-3 / LANG-4

2026-12-27 기준 [OHI](https://ohi.pat.im/) 페이지와 등록 메타데이터를 대조했다. [주요 등록부](https://ohi.pat.im/keyboard_layouts.js) 15개, [보충 등록부](https://ohi.pat.im/additional_layouts.js) 54개다. 주석이 아닌 push 호출의 type_name만 집계했다. 따라서 연구·시험용 항목도 포함하며, 화면 기본 목록과는 다르다. OHI 구현 또는 데이터 테이블을 배포물에 넣지 않았다.

## 지원 범위
등록 ID 69개 중 다음 7개에 대한 엔진 경로가 있다. 이 수치는 **완전 호환률이 아니다.** 모든 키·확장 부호·옛한글·GUI 검증을 뜻하지 않는다.

|ID|동작과 제한|
|---|---|
|QWERTY, Dvorak, Colemak, Workman|영문 QWERTY 물리 키 위치를 변환. 대소문자와 기호 구별. QWERTZ/AZERTY 기반 키 위치 보정은 별도 미지원.|
|2-KSX5002|dubeolsik 별칭. 현대 음절 11,172자 조합, 자모 삭제, 겹받침 재음절화.|
|3-90, 3-91|초성·종성 분리, 중성 조합, 일부 복합 종성 직입력. 3-91은 받침·숫자·구두점 위치가 다름. 단독 겹받침과 특수 기호 확장의 OHI 동등성 미검증.|

추가로 OHI 목록 외 cheonjiin, naratgul 두 배열은 원시 숫자 키와 시간 입력을 구분한다. raw push에서 |는 무공백 경계, push_at은 단조 증가 밀리초를 받는다. 천지인 자음과 나랏글 3·6의 같은 키가 600ms 이상 간격이면 새 항목이다. 시각 역행도 분리한다. 두벌식이나 다른 글쇠로 넘어갈 때 이 제한을 두지 않는다. 600ms는 초기 구현값이지 기기별 권장값이 아니다.

## 미지원 ID 62개 (대체 배열로 위장하지 않음)

- 두벌식 (7): 2-KSX5002-y, 2-KPS9256, 2-GJS, 2-HGS_1952, 2-Jang_1953, 2-Bag_Song_1968, 2-Gaon26KM. 옛한글·북한 표준·전신 자판별 별도 검증 필요.
- 타자기 (4): 4t-1969, 3t-Oesol, 4t-1985, 3t-Gong_Munjang. 타자기별 벌 구분과 동작 규칙 필요.
- 세벌식 (28): 3-93-y, 3-sun2014, 3-91_noshift, 3-87, 3-89, 3-891, 3-95, 3-sun1990, 3-Gaon38A, 3-2011, 3-2011-y, 3-2012, 3-2012-y, 314, 314_gm, 3-2014, 3-2014-y, 3-2015, 3-2015-y, 3-2015M, 3-2015P, 3-2015P-y, 3-P3, 3-P2, 3-D1, 3-D1-y, 3-D2, 3-D2-y.
- 혼합형 (1): 3-18Na. 무시프트, 갈마들이 등 문맥별 글쇠 선택을 단순 표로 대체하지 않는다.
- 신세벌식 (12): Sin3-P2, Sin3-P2-y, Sin3-1995, Sin3-BGN, Sin3-2003, Sin3-2012, Sin3-2015, Sin3-M, Sin3-P, Sin3-P-y, Sin3-Gongdong, Sin3-Cham. 보조 배열 및 전환 상태 필요.
- 한손 (3): LGG3-OH-R, LGG3-OH-L, LGG3-OH-OHK. 단순 화면 좌우 이동과 다르다.
- 모아치기 (7): 3m-Semoe, 3m-Anmatae, 3m-Semoe2014, 3m-Semoe2015, 3m-Semoe2016, 3m-Semoe2017, 3m-test. 동시 누름, 키 해제와 약어 규칙이 필요하다.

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
