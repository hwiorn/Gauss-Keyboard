package com.gausskeyboard

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.sqrt

/**
 * Pure-Kotlin Android voice capture controller with strict monotonic stages:
 * `IDLE -> RECORDING -> RECOGNIZING -> IDLE`.
 *
 * - Checks `RECORD_AUDIO` permission safely without crashing.
 * - Uses `SpeechRecognizer` when available on the device, or falls back to
 *   direct `AudioRecord` (16 kHz mono PCM16) with live RMS meter and silence VAD auto-stop.
 * - Handles headless / no-mic environments gracefully without throwing.
 * - Immediately cancels & releases hardware on `stop()` / `cancel()` / blur / sensitive focus.
 */
class GaussVoiceController(
    private val context: Context,
    private val listener: Listener,
) {
    enum class Stage(val rank: Int) {
        IDLE(0),
        RECORDING(1),
        RECOGNIZING(2),
    }

    interface Listener {
        fun onStageChanged(stage: Stage, statusText: String)
        fun onRmsLevel(level: Int)
        fun onTranscriptReady(rawText: String)
        fun onVoiceError(message: String)
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val stageRank = AtomicInteger(Stage.IDLE.rank)
    private val active = AtomicBoolean(false)

    private var speechRecognizer: SpeechRecognizer? = null
    private var audioRecord: AudioRecord? = null
    private var captureThread: Thread? = null
    private var lastPartial: String = ""

    val currentStage: Stage
        get() = when (stageRank.get()) {
            Stage.RECORDING.rank -> Stage.RECORDING
            Stage.RECOGNIZING.rank -> Stage.RECOGNIZING
            else -> Stage.IDLE
        }

    fun isActive(): Boolean = active.get() || currentStage != Stage.IDLE

    fun hasRecordPermission(): Boolean =
        context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    /**
     * Start voice dictation for the active locale tag (e.g., "ko-KR", "en-US").
     * Returns `true` if capture started, `false` if blocked (missing permission or already active).
     */
    fun start(localeTag: String): Boolean {
        if (!hasRecordPermission()) {
            emitError("마이크 권한 필요 · Gauss 설정에서 허용")
            return false
        }
        if (isActive()) {
            stop()
            return false
        }

        lastPartial = ""
        active.set(true)
        advanceStage(Stage.RECORDING, "🎙 녹음 중")

        if (runCatching { SpeechRecognizer.isRecognitionAvailable(context) }.getOrDefault(false)) {
            if (startSpeechRecognizer(localeTag)) return true
        }
        return startAudioRecordVad()
    }

    /** Transition `RECORDING -> RECOGNIZING` and finalize capture cleanly. */
    fun stop() {
        if (!active.getAndSet(false)) {
            if (currentStage != Stage.IDLE) resetToIdle()
            return
        }
        advanceStage(Stage.RECOGNIZING, "인식 중…")

        val sr = speechRecognizer
        if (sr != null) {
            mainHandler.post {
                runCatching { sr.stopListening() }
            }
            return
        }

        // Direct AudioRecord path: wait briefly for thread release and finish cleanly
        releaseAudioRecord()
        val fallback = lastPartial.trim()
        resetToIdle()
        if (fallback.isNotEmpty()) {
            mainHandler.post { listener.onTranscriptReady(fallback) }
        } else {
            emitError("오프라인 음성 인식기 없음 (녹음 완료)")
        }
    }

    /** Immediate cancel & hardware release (blur / sensitive field / master off). */
    fun cancel() {
        active.set(false)
        lastPartial = ""
        releaseSpeechRecognizer()
        releaseAudioRecord()
        resetToIdle()
    }

    private fun startSpeechRecognizer(localeTag: String): Boolean {
        return try {
            val sr = SpeechRecognizer.createSpeechRecognizer(context)
            speechRecognizer = sr
            sr.setRecognitionListener(
                object : RecognitionListener {
                    override fun onReadyForSpeech(params: Bundle?) {
                        advanceStage(Stage.RECORDING, "🎙 녹음 중")
                    }

                    override fun onBeginningOfSpeech() {
                        advanceStage(Stage.RECORDING, "🎙 녹음 중")
                    }

                    override fun onRmsChanged(rmsdB: Float) {
                        if (currentStage != Stage.RECORDING) return
                        val level = (((rmsdB + 2f) / 12f).coerceIn(0f, 1f) * 4f).toInt().coerceIn(0, 4)
                        mainHandler.post { listener.onRmsLevel(level) }
                    }

                    override fun onBufferReceived(buffer: ByteArray?) = Unit

                    override fun onEndOfSpeech() {
                        if (active.getAndSet(false)) {
                            advanceStage(Stage.RECOGNIZING, "인식 중…")
                        }
                    }

                    override fun onError(error: Int) {
                        val partial = lastPartial.trim()
                        active.set(false)
                        releaseSpeechRecognizer()
                        resetToIdle()
                        if (partial.isNotEmpty()) {
                            mainHandler.post { listener.onTranscriptReady(partial) }
                        } else {
                            val msg = when (error) {
                                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "마이크 권한 필요 · Gauss 설정에서 허용"
                                SpeechRecognizer.ERROR_NO_MATCH,
                                SpeechRecognizer.ERROR_SPEECH_TIMEOUT,
                                -> "음성이 감지되지 않았습니다"
                                else -> "음성 인식 중지됨"
                            }
                            emitError(msg)
                        }
                    }

                    override fun onResults(results: Bundle?) {
                        val best = results
                            ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                            ?.firstOrNull()
                            ?.trim()
                            .orEmpty()
                            .ifEmpty { lastPartial.trim() }
                        active.set(false)
                        releaseSpeechRecognizer()
                        resetToIdle()
                        if (best.isNotEmpty()) {
                            mainHandler.post { listener.onTranscriptReady(best) }
                        }
                    }

                    override fun onPartialResults(partialResults: Bundle?) {
                        val partial = partialResults
                            ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                            ?.firstOrNull()
                            ?.trim()
                            .orEmpty()
                        if (partial.isNotEmpty()) lastPartial = partial
                    }

                    override fun onEvent(eventType: Int, params: Bundle?) = Unit
                },
            )
            val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                putExtra(RecognizerIntent.EXTRA_LANGUAGE, localeTag)
                putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
            }
            sr.startListening(intent)
            true
        } catch (_: Throwable) {
            releaseSpeechRecognizer()
            false
        }
    }

    /**
     * Direct 16 kHz mono PCM16 capture with RMS energy meter + silence VAD auto-stop.
     * Safe on headless/no-mic environments (fails cleanly without throwing).
     */
    private fun startAudioRecordVad(): Boolean {
        val sampleRate = 16_000
        val minBuf = AudioRecord.getMinBufferSize(
            sampleRate,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) {
            active.set(false)
            resetToIdle()
            emitError("마이크 장치를 사용할 수 없습니다")
            return false
        }

        val recorder = try {
            AudioRecord(
                MediaRecorder.AudioSource.VOICE_RECOGNITION,
                sampleRate,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                minBuf * 2,
            )
        } catch (_: Throwable) {
            null
        }

        if (recorder == null || recorder.state != AudioRecord.STATE_INITIALIZED) {
            runCatching { recorder?.release() }
            active.set(false)
            resetToIdle()
            emitError("마이크 초기화 실패")
            return false
        }

        audioRecord = recorder
        val thread = Thread(
            {
                val frame = ShortArray(1600) // 100ms @ 16 kHz
                var heardSpeech = false
                var silentFrames = 0
                var totalFrames = 0
                try {
                    recorder.startRecording()
                    while (active.get() && !Thread.currentThread().isInterrupted) {
                        val read = recorder.read(frame, 0, frame.size)
                        if (read <= 0) break
                        totalFrames++
                        var sumSq = 0.0
                        for (i in 0 until read) {
                            val s = frame[i].toDouble() / 32768.0
                            sumSq += s * s
                        }
                        val rms = sqrt(sumSq / read.toDouble())
                        val level = when {
                            rms > 0.16 -> 4
                            rms > 0.08 -> 3
                            rms > 0.035 -> 2
                            rms > 0.012 -> 1
                            else -> 0
                        }
                        if (currentStage == Stage.RECORDING) {
                            mainHandler.post { listener.onRmsLevel(level) }
                        }
                        if (rms >= 0.025) {
                            heardSpeech = true
                            silentFrames = 0
                        } else if (heardSpeech) {
                            silentFrames++
                            // 1.5s trailing silence auto-stop
                            if (silentFrames >= 15) {
                                mainHandler.post { stop() }
                                break
                            }
                        } else if (totalFrames >= 80) {
                            // 8s initial silence timeout
                            mainHandler.post { stop() }
                            break
                        }
                    }
                } catch (_: Throwable) {
                    mainHandler.post {
                        if (active.getAndSet(false)) {
                            resetToIdle()
                            emitError("마이크 녹음 중단됨")
                        }
                    }
                } finally {
                    runCatching { recorder.stop() }
                    runCatching { recorder.release() }
                    if (audioRecord === recorder) audioRecord = null
                }
            },
            "gauss-voice-vad",
        )
        captureThread = thread
        thread.start()
        return true
    }

    private fun releaseSpeechRecognizer() {
        val sr = speechRecognizer ?: return
        speechRecognizer = null
        mainHandler.post {
            runCatching { sr.cancel() }
            runCatching { sr.destroy() }
        }
    }

    private fun releaseAudioRecord() {
        captureThread?.interrupt()
        captureThread = null
        val rec = audioRecord ?: return
        audioRecord = null
        runCatching { rec.stop() }
        runCatching { rec.release() }
    }

    private fun advanceStage(next: Stage, statusText: String) {
        while (true) {
            val cur = stageRank.get()
            if (next.rank <= cur && next != Stage.IDLE) return
            if (stageRank.compareAndSet(cur, next.rank)) {
                mainHandler.post { listener.onStageChanged(next, statusText) }
                return
            }
        }
    }

    private fun resetToIdle() {
        stageRank.set(Stage.IDLE.rank)
        mainHandler.post { listener.onStageChanged(Stage.IDLE, "") }
    }

    private fun emitError(message: String) {
        mainHandler.post { listener.onVoiceError(message) }
    }
}
