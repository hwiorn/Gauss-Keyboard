# DEV4 — 공개 PCM 음성 경로 검증

입력은 [공식 Cohere Nano 테스트 음원](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/blob/d99838e261282b5198596c33d7a106ca66230ff0/tests/audio/ko_kr-1679__row_000071.wav)의 WAV 컨테이너를 제거한 16 kHz 단일 채널 signed 16-bit little endian 10.02초 PCM으로 한정한다. 출력은 같은 리비전 tests/samples.json의 verbatim 모델 출력과 비교한다. 사람 기준 정답률은 아니다. 오디오와 가중치는 저장소에 포함하지 않는다.

```sh
python3 -B tests/isolated/voice_fixture.py
python3 -B tests/isolated/voice_fixture.py "$KEYBOARD" "$ASR" "$VAD" "$Q8" "$PCM"
```

세 실행 파일은 각각 신뢰하는 릴리스 빌드의 gauss-keyboard, gauss-asr, gauss-vad이다. Q8은 공식 체크포인트·토크나이저에서 생성한 SHA-256 9a773afada4074c0e28f4978c2abc63db32096a52229271c70e673267988eca2 팩이다. 실행 전 모델 복사본을 위한 임시 공간 500 MB 이상이 필요하다. 별도 HOME과 최소 환경을 사용하며 표준입력·파일만으로 실행한다. 인자를 생략하면 경계 검사 3건만 수행한다.

- 원격 4 vCPU / 8 GB: 모델 없음 → 설치 → 준비 → CLI PCM 인식. VAD 없음과 builtin 모두 공식 출력 및 마이크 꺼짐 인식 상태를 확인했다.
- 별도 GAS1 프로세스의 최초 기동부터 준비까지 3.368초, 첫 결과까지 7.976초(준비 시간 포함), 같은 프로세스의 다음 인식 4.643초. 표준입력을 닫지 않고 60.049초 유휴 후 성공 종료했다. 단일 실행이며 디스크 캐시는 비우지 않았다. CLI의 단발 경로와 GAS1 직접 호출을 구분한다.
- 미검증: 녹음·마이크·GUI 출력을 시험하지 않았다. 노드에 /dev/snd 노출, /usr/bin/arecord 부재 및 비권한 네임스페이스 생성 불가로 장치 격리를 보장할 수 없다. 녹음·로딩 중 표시와 취소 시 버퍼 폐기는 실제 장치를 전혀 노출하지 않는 별도 ALSA 파일 전용 환경에서 검증해야 한다.
