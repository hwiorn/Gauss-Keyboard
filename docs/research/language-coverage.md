# 주요 언어팩 데이터와 검증 범위

Gauss가 직접 작성한 예문과 경로로, 저장소의 MIT 조건을 적용한다. Maliit에서 비교한 것은 플러그인 ID 목록뿐이다. 외부 사전·코드·모델을 포함하거나 자동으로 다운로드하지 않는다.

- 43개 ID: ar az be bg bs ca chewing cs da de el en en@dv eo es fa fi fr fr-ch gd he hr hu is it ja ko lt lv mk nb nl pinyin pl pt ro ru sl sr sv th tr uk. 이는 언어 수가 아니다. 프랑스어와 영어는 자판 변형을 포함하고 중국어는 주음·병음을 구분한다.
- src/language/catalogue.rs 의 각 항목은 언어 태그, 대표 배열 이름, 입력 방식, 오른쪽에서 왼쪽으로 쓰는지 여부와 문장 단위 예문을 제공한다. 배열은 이름 메타데이터로, 실제 OS 배열이 바뀌는 것은 아니다. 공백은 예문 안 어절 경계, 슬래시는 문맥 재설정, 콜론 뒤는 원형 단어와 다른 키 경로다. 로마자 힌트는 예문에 한정된 표기이며 완전한 전사 표준이 아니다.
- export_builtin(id) 바이트를 JSON 파일로 저장하고 gauss-keyboard --pack FILE --swipe kalimera 로 el 후보를 검사한다. LanguageEngine::empty와 install_builtin으로 개별 사전 또는 복수의 활성 언어를 구성할 수 있다. 기본 엔진은 모두 합치며 충돌 시 기본 7개 언어의 빈도를 우선한다. 내보내는 사전에 개인 학습 통계는 포함되지 않는다.
- tests/language_catalogue.rs는 ID 누락·중복, 방향, 사전 검증, 각 어절 키 경로의 후보 포함, 여러 문자 혼합, 실제 CLI 경로를 검사한다. 이 결과는 대규모 문장 정확도, 후보 1위 보장, 중국어·일본어 변환기, 태국어 분절기, 원어민 검수, 전체 언어 동등 지원의 증거가 아니다.
