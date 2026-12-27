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
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.sqrt

/**
 * Pure-Kotlin Android voice capture & Local/BYOK HTTP controller with strict monotonic stages:
 * `IDLE -> RECORDING -> RECOGNIZING -> IDLE`.
 *
 * - Checks `RECORD_AUDIO` permission safely without crashing.
 * - When a safe Local/BYOK `asrUrl` is configured (`https://` or local loopback/host IP),
 *   captures 16 kHz mono PCM16 via `AudioRecord` (capped at 60s / ~1.9 MB), encodes a valid
 *   44-byte RIFF/WAV header, and POSTs `multipart/form-data` to `/v1/audio/transcriptions`.
 * - When `asrUrl` is empty, uses `SpeechRecognizer` when available or `AudioRecord` VAD fallback.
 * - Provides optional OpenAI-compatible `/v1/chat/completions` register rewrite with strict
 *   Tier 1 fallback on error (zero silent paid fallback, REQ-AI-4).
 * - Immediately cancels & releases hardware on `stop()` / `cancel()` / blur / sensitive focus.
 */
class GaussVoiceController(
    private val context: Context,
    private val listener: Listener,
) {
    data class VoiceSessionConfig(
        val localeTag: String,
        val asrUrl: String = "",
        val asrModel: String = GaussPrefs.DEFAULT_ASR_MODEL,
        val apiKey: String = "",
    )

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
    private val cancelled = AtomicBoolean(false)

    private var activeConfig: VoiceSessionConfig = VoiceSessionConfig("ko-KR")
    private var speechRecognizer: SpeechRecognizer? = null
    private var audioRecord: AudioRecord? = null
    private var captureThread: Thread? = null
    private var networkThread: Thread? = null
    private var lastPartial: String = ""

    private val pcmLock = Any()
    private var pcmBuffer: ByteArrayOutputStream? = null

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
     * Start voice dictation with optional Local/BYOK ASR endpoint configuration.
     * Returns `true` if capture started, `false` if blocked (missing permission or already active).
     */
    fun start(config: VoiceSessionConfig): Boolean {
        if (!hasRecordPermission()) {
            emitError("마이크 권한 필요 · Gauss 설정에서 허용")
            return false
        }
        if (isActive()) {
            stop()
            return false
        }

        val useCustomAsr = config.asrUrl.isNotBlank() && GaussPrefs.isSafeVoiceEndpoint(config.asrUrl)
        if (config.asrUrl.isNotBlank() && !useCustomAsr) {
            emitError("안전하지 않은 ASR URL이 차단되었습니다")
            return false
        }

        activeConfig = config
        lastPartial = ""
        cancelled.set(false)
        synchronized(pcmLock) {
            pcmBuffer = if (useCustomAsr) ByteArrayOutputStream(32_000) else null
        }

        active.set(true)
        advanceStage(Stage.RECORDING, "🎙 녹음 중")

        if (!useCustomAsr && runCatching { SpeechRecognizer.isRecognitionAvailable(context) }.getOrDefault(false)) {
            if (startSpeechRecognizer(config.localeTag)) return true
        }
        return startAudioRecordVad(bufferPcm = useCustomAsr)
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

        val thread = captureThread
        releaseAudioRecord()
        runCatching { thread?.join(400) }

        val cfg = activeConfig
        val pcmBytes = synchronized(pcmLock) {
            val out = pcmBuffer?.toByteArray()
            pcmBuffer = null
            out
        }

        if (cfg.asrUrl.isNotBlank() && GaussPrefs.isSafeVoiceEndpoint(cfg.asrUrl)) {
            if (pcmBytes == null || pcmBytes.size < MIN_PCM_BYTES) {
                resetToIdle()
                emitError("녹음된 음성이 너무 짧습니다")
                return
            }
            val wav = encodeWavPcm16Mono(pcmBytes, SAMPLE_RATE)
            uploadWavToAsr(cfg, wav)
            return
        }

        val fallback = lastPartial.trim()
        resetToIdle()
        if (fallback.isNotEmpty()) {
            mainHandler.post { listener.onTranscriptReady(fallback) }
        } else {
            emitError("오프라인 음성 인식기 없음 (녹음 완료)")
        }
    }

    /** Immediate cancel & hardware/network release (blur / sensitive field / master off). */
    fun cancel() {
        cancelled.set(true)
        active.set(false)
        lastPartial = ""
        synchronized(pcmLock) { pcmBuffer = null }
        releaseSpeechRecognizer()
        releaseAudioRecord()
        networkThread?.interrupt()
        networkThread = null
        resetToIdle()
    }

    /**
     * Optional OpenAI-compatible `/v1/chat/completions` register rewrite.
     * Falls back cleanly (`onResult(null)`) on any HTTP/network/parse error without ever
     * silently switching to another provider (`REQ-AI-4`).
     */
    fun rewriteWithLlm(
        llmUrl: String,
        llmModel: String,
        apiKey: String,
        systemPrompt: String,
        userText: String,
        onResult: (String?) -> Unit,
    ) {
        if (!GaussPrefs.isSafeVoiceEndpoint(llmUrl) || systemPrompt.isBlank() || userText.isBlank()) {
            mainHandler.post { onResult(null) }
            return
        }
        val thread = Thread(
            {
                val rewritten = runCatching {
                    postChatCompletion(llmUrl, llmModel, apiKey, systemPrompt, userText)
                }.getOrNull()
                if (!cancelled.get()) {
                    mainHandler.post { onResult(rewritten) }
                }
            },
            "gauss-voice-llm",
        )
        networkThread = thread
        thread.start()
    }

    private fun uploadWavToAsr(cfg: VoiceSessionConfig, wavBytes: ByteArray) {
        val thread = Thread(
            {
                var conn: HttpURLConnection? = null
                try {
                    val boundary = "----GaussBoundary${UUID.randomUUID().toString().replace("-", "")}"
                    conn = (URL(cfg.asrUrl).openConnection() as HttpURLConnection).apply {
                        requestMethod = "POST"
                        connectTimeout = HTTP_TIMEOUT_MS
                        readTimeout = HTTP_TIMEOUT_MS
                        doInput = true
                        doOutput = true
                        useCaches = false
                        setRequestProperty("Content-Type", "multipart/form-data; boundary=$boundary")
                        if (cfg.apiKey.isNotBlank()) {
                            setRequestProperty("Authorization", "Bearer ${cfg.apiKey}")
                        }
                    }

                    val shortLang = cfg.localeTag.substringBefore('-').lowercase().ifEmpty { "ko" }
                    DataOutputStream(conn.outputStream).use { out ->
                        writeFormField(out, boundary, "model", cfg.asrModel)
                        writeFormField(out, boundary, "language", shortLang)
                        out.writeBytes("--$boundary\r\n")
                        out.writeBytes(
                            "Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n",
                        )
                        out.writeBytes("Content-Type: audio/wav\r\n\r\n")
                        out.write(wavBytes)
                        out.writeBytes("\r\n--$boundary--\r\n")
                        out.flush()
                    }

                    val status = conn.responseCode
                    val stream = if (status in 200..299) conn.inputStream else conn.errorStream
                    val body = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()

                    if (cancelled.get()) return@Thread
                    resetToIdle()

                    if (status !in 200..299) {
                        emitError("음성 인식 서버 오류 (HTTP $status)")
                        return@Thread
                    }

                    val transcript = runCatching {
                        JSONObject(body).optString("text", "").trim()
                    }.getOrDefault("")

                    if (transcript.isNotEmpty()) {
                        mainHandler.post { listener.onTranscriptReady(transcript) }
                    } else {
                        emitError("인식된 텍스트가 없습니다")
                    }
                } catch (_: Throwable) {
                    if (!cancelled.get()) {
                        resetToIdle()
                        emitError("음성 인식 서버에 연결할 수 없습니다")
                    }
                } finally {
                    runCatching { conn?.disconnect() }
                }
            },
            "gauss-voice-asr",
        )
        networkThread = thread
        thread.start()
    }

    private fun postChatCompletion(
        llmUrl: String,
        llmModel: String,
        apiKey: String,
        systemPrompt: String,
        userText: String,
    ): String? {
        var conn: HttpURLConnection? = null
        return try {
            val payload = JSONObject().apply {
                put("model", llmModel)
                put("temperature", 0.2)
                put(
                    "messages",
                    JSONArray().apply {
                        put(
                            JSONObject().apply {
                                put("role", "system")
                                put("content", systemPrompt)
                            },
                        )
                        put(
                            JSONObject().apply {
                                put("role", "user")
                                put("content", userText)
                            },
                        )
                    },
                )
            }.toString()

            conn = (URL(llmUrl).openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                connectTimeout = HTTP_TIMEOUT_MS
                readTimeout = HTTP_TIMEOUT_MS
                doInput = true
                doOutput = true
                useCaches = false
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
                if (apiKey.isNotBlank()) {
                    setRequestProperty("Authorization", "Bearer $apiKey")
                }
            }
            conn.outputStream.use { it.write(payload.toByteArray(Charsets.UTF_8)) }

            val status = conn.responseCode
            if (status !in 200..299) return null
            val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            val content = JSONObject(body)
                .optJSONArray("choices")
                ?.optJSONObject(0)
                ?.optJSONObject("message")
                ?.optString("content", "")
                ?.trim()
                .orEmpty()
            sanitizeInlineOutput(content).ifEmpty { null }
        } finally {
            runCatching { conn?.disconnect() }
        }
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
     * Direct 16 kHz mono PCM16 capture with optional in-memory PCM buffering (capped at 60s),
     * live RMS energy meter, and silence VAD auto-stop.
     */
    private fun startAudioRecordVad(bufferPcm: Boolean): Boolean {
        val minBuf = AudioRecord.getMinBufferSize(
            SAMPLE_RATE,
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
                SAMPLE_RATE,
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
                val byteFrame = ByteArray(frame.size * 2)
                var heardSpeech = false
                var silentFrames = 0
                var totalFrames = 0
                var totalBytes = 0
                try {
                    recorder.startRecording()
                    while (active.get() && !Thread.currentThread().isInterrupted) {
                        val read = recorder.read(frame, 0, frame.size)
                        if (read <= 0) break
                        totalFrames++
                        if (bufferPcm && totalBytes < MAX_PCM_BYTES) {
                            val bytesToWrite = minOf(read * 2, MAX_PCM_BYTES - totalBytes)
                            val samplesToWrite = bytesToWrite / 2
                            for (i in 0 until samplesToWrite) {
                                val s = frame[i].toInt()
                                byteFrame[i * 2] = (s and 0xFF).toByte()
                                byteFrame[i * 2 + 1] = ((s ushr 8) and 0xFF).toByte()
                            }
                            synchronized(pcmLock) {
                                pcmBuffer?.write(byteFrame, 0, samplesToWrite * 2)
                            }
                            totalBytes += samplesToWrite * 2
                            if (totalBytes >= MAX_PCM_BYTES) {
                                mainHandler.post { stop() }
                                break
                            }
                        }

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
                            if (silentFrames >= 15) {
                                mainHandler.post { stop() }
                                break
                            }
                        } else if (totalFrames >= 80) {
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

    companion object {
        private const val SAMPLE_RATE = 16_000
        private const val MAX_SECONDS = 60
        private const val MAX_PCM_BYTES = SAMPLE_RATE * 2 * MAX_SECONDS // ~1.92 MB
        private const val MIN_PCM_BYTES = 1600 // 50ms minimum
        private const val HTTP_TIMEOUT_MS = 15_000

        /** Encode raw 16-bit little-endian mono PCM into a standard 44-byte RIFF/WAV container. */
        fun encodeWavPcm16Mono(pcmBytes: ByteArray, sampleRate: Int = SAMPLE_RATE): ByteArray {
            val dataLen = pcmBytes.size
            val chunkSize = 36 + dataLen
            val byteRate = sampleRate * 2 // mono * 16-bit
            val out = ByteArray(44 + dataLen)

            fun putAscii(offset: Int, s: String) {
                for (i in s.indices) out[offset + i] = s[i].code.toByte()
            }
            fun putIntLE(offset: Int, v: Int) {
                out[offset] = (v and 0xFF).toByte()
                out[offset + 1] = ((v ushr 8) and 0xFF).toByte()
                out[offset + 2] = ((v ushr 16) and 0xFF).toByte()
                out[offset + 3] = ((v ushr 24) and 0xFF).toByte()
            }
            fun putShortLE(offset: Int, v: Int) {
                out[offset] = (v and 0xFF).toByte()
                out[offset + 1] = ((v ushr 8) and 0xFF).toByte()
            }

            putAscii(0, "RIFF")
            putIntLE(4, chunkSize)
            putAscii(8, "WAVE")
            putAscii(12, "fmt ")
            putIntLE(16, 16) // PCM fmt chunk size
            putShortLE(20, 1) // PCM format = 1
            putShortLE(22, 1) // channels = 1 (mono)
            putIntLE(24, sampleRate)
            putIntLE(28, byteRate)
            putShortLE(32, 2) // block align
            putShortLE(34, 16) // bits per sample
            putAscii(36, "data")
            putIntLE(40, dataLen)
            System.arraycopy(pcmBytes, 0, out, 44, dataLen)
            return out
        }

        private fun writeFormField(out: DataOutputStream, boundary: String, name: String, value: String) {
            out.writeBytes("--$boundary\r\n")
            out.writeBytes("Content-Disposition: form-data; name=\"$name\"\r\n\r\n")
            out.write(value.toByteArray(Charsets.UTF_8))
            out.writeBytes("\r\n")
        }

        private fun sanitizeInlineOutput(text: String): String {
            val sb = StringBuilder(text.length)
            for (ch in text) {
                if (ch == '\n' || ch == '\r' || ch == '\t') {
                    sb.append(' ')
                } else if (ch.code >= 0x20 && ch.code != 0x7F) {
                    sb.append(ch)
                }
            }
            return sb.toString().replace(Regex("\\s+"), " ").trim()
        }
    }
}
