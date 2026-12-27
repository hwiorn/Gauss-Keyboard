package com.gausskeyboard

import android.app.KeyguardManager
import android.content.Context
import android.content.SharedPreferences
import android.os.UserManager
import org.json.JSONArray
import org.json.JSONObject

/**
 * App-private persistent settings for Gauss Keyboard Android (`allowBackup="false"`, zero secrets).
 * Direct Boot safe: falls back to device-protected storage when the user is not yet unlocked.
 */
class GaussPrefs(context: Context) {
    private val storageContext: Context = run {
        val app = context.applicationContext
        val um = app.getSystemService(Context.USER_SERVICE) as? UserManager
        if (um != null && !um.isUserUnlocked) {
            app.createDeviceProtectedStorageContext()
        } else {
            app
        }
    }

    private val prefs: SharedPreferences =
        storageContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val secretPrefs: SharedPreferences =
        storageContext.getSharedPreferences(SECRET_PREFS_NAME, Context.MODE_PRIVATE)

    var hapticsEnabled: Boolean
        get() = prefs.getBoolean(KEY_HAPTICS, true)
        set(v) = prefs.edit().putBoolean(KEY_HAPTICS, v).apply()

    var flickSubLabels: Boolean
        get() = prefs.getBoolean(KEY_FLICK_SUB, true)
        set(v) = prefs.edit().putBoolean(KEY_FLICK_SUB, v).apply()

    var swipeEnabled: Boolean
        get() = prefs.getBoolean(KEY_SWIPE, true)
        set(v) = prefs.edit().putBoolean(KEY_SWIPE, v).apply()

    var codingRowEnabled: Boolean
        get() = prefs.getBoolean(KEY_CODING_ROW, true)
        set(v) = prefs.edit().putBoolean(KEY_CODING_ROW, v).apply()

    /** Strict opt-in per REQ-UI-5 (default false). */
    var clipboardHistoryEnabled: Boolean
        get() = prefs.getBoolean(KEY_CLIPBOARD_OPT_IN, false)
        set(v) = prefs.edit().putBoolean(KEY_CLIPBOARD_OPT_IN, v).apply()

    var keyHeightScale: String
        get() = prefs.getString(KEY_HEIGHT_SCALE, "standard") ?: "standard"
        set(v) {
            val clean = if (v in VALID_SCALES) v else "standard"
            prefs.edit().putString(KEY_HEIGHT_SCALE, clean).apply()
        }

    var calibrationResetAt: Long
        get() = prefs.getLong(KEY_CAL_RESET_AT, 0L)
        set(v) = prefs.edit().putLong(KEY_CAL_RESET_AT, v).apply()

    /** Master voice toggle (REQ-VOICE-4). */
    var voiceEnabled: Boolean
        get() = prefs.getBoolean(KEY_VOICE_ENABLED, true)
        set(v) = prefs.edit().putBoolean(KEY_VOICE_ENABLED, v).apply()

    /** Default voice register (default "raw" per REQ-VOICE-11). */
    var voiceRegister: String
        get() = prefs.getString(KEY_VOICE_REGISTER, "raw") ?: "raw"
        set(v) {
            val clean = if (v in VALID_REGISTERS) v else "raw"
            prefs.edit().putString(KEY_VOICE_REGISTER, clean).apply()
        }

    /** Offline deterministic filler cleanup toggle. */
    var voiceFillerCleanup: Boolean
        get() = prefs.getBoolean(KEY_VOICE_FILLER, true)
        set(v) = prefs.edit().putBoolean(KEY_VOICE_FILLER, v).apply()

    /** Optional Local / BYOK OpenAI-compatible ASR endpoint (`/v1/audio/transcriptions`). Never exported. */
    var asrEndpointUrl: String
        get() = prefs.getString(KEY_ASR_URL, "")?.trim().orEmpty()
        set(v) {
            val trimmed = v.trim()
            if (trimmed.isEmpty() || isSafeVoiceEndpoint(trimmed)) {
                prefs.edit().putString(KEY_ASR_URL, trimmed).apply()
            }
        }

    var asrModel: String
        get() = prefs.getString(KEY_ASR_MODEL, DEFAULT_ASR_MODEL)?.trim().orEmpty().ifEmpty { DEFAULT_ASR_MODEL }
        set(v) = prefs.edit().putString(KEY_ASR_MODEL, v.trim().ifEmpty { DEFAULT_ASR_MODEL }).apply()

    /** Optional Local / BYOK OpenAI-compatible LLM endpoint (`/v1/chat/completions`). Never exported. */
    var llmEndpointUrl: String
        get() = prefs.getString(KEY_LLM_URL, "")?.trim().orEmpty()
        set(v) {
            val trimmed = v.trim()
            if (trimmed.isEmpty() || isSafeVoiceEndpoint(trimmed)) {
                prefs.edit().putString(KEY_LLM_URL, trimmed).apply()
            }
        }

    var llmModel: String
        get() = prefs.getString(KEY_LLM_MODEL, DEFAULT_LLM_MODEL)?.trim().orEmpty().ifEmpty { DEFAULT_LLM_MODEL }
        set(v) = prefs.edit().putString(KEY_LLM_MODEL, v.trim().ifEmpty { DEFAULT_LLM_MODEL }).apply()

    /** Optional BYOK API key stored in separate app-private prefs (`gauss_voice_api_key`). NEVER exported. */
    var voiceApiKey: String
        get() = secretPrefs.getString(KEY_VOICE_API_KEY, "")?.trim().orEmpty()
        set(v) = secretPrefs.edit().putString(KEY_VOICE_API_KEY, v.trim()).apply()

    var snippets: List<String>
        get() {
            val raw = prefs.getString(KEY_SNIPPETS, null) ?: return DEFAULT_SNIPPETS
            return runCatching {
                val arr = JSONArray(raw)
                buildList(arr.length()) {
                    for (i in 0 until arr.length()) {
                        val s = arr.optString(i, "")
                        if (s.isNotEmpty()) add(s)
                    }
                }.ifEmpty { DEFAULT_SNIPPETS }
            }.getOrDefault(DEFAULT_SNIPPETS)
        }
        set(list) {
            val arr = JSONArray()
            list.take(32).filter { it.isNotBlank() && it.length <= 256 }.forEach { arr.put(it) }
            prefs.edit().putString(KEY_SNIPPETS, arr.toString()).apply()
        }

    fun heightMultiplier(): Float = when (keyHeightScale) {
        "compact" -> 0.88f
        "tall" -> 1.14f
        else -> 1.0f
    }

    fun markCalibrationReset() {
        calibrationResetAt = System.currentTimeMillis()
    }

    /** Secret-free JSON backup export. */
    fun exportJson(): String {
        val obj = JSONObject()
        obj.put("schema_version", 1)
        obj.put("haptics_enabled", hapticsEnabled)
        obj.put("flick_sub_labels", flickSubLabels)
        obj.put("swipe_enabled", swipeEnabled)
        obj.put("coding_row_enabled", codingRowEnabled)
        obj.put("clipboard_history_enabled", clipboardHistoryEnabled)
        obj.put("key_height_scale", keyHeightScale)
        obj.put("voice_enabled", voiceEnabled)
        obj.put("voice_register", voiceRegister)
        obj.put("voice_filler_cleanup", voiceFillerCleanup)
        val arr = JSONArray()
        snippets.forEach { arr.put(it) }
        obj.put("snippets", arr)
        return obj.toString(2)
    }

    /**
     * Atomic secret-free JSON import: rejects malformed JSON, unknown secret keys,
     * or invalid values without mutating existing preferences.
     */
    fun importJson(raw: String): Boolean {
        val obj = runCatching { JSONObject(raw) }.getOrNull() ?: return false
        val forbidden = setOf(
            "api_key",
            "apikey",
            "voice_api_key",
            "token",
            "secret",
            "password",
            "credential",
            "asr_endpoint_url",
            "llm_endpoint_url",
        )
        val keys = obj.keys()
        while (keys.hasNext()) {
            val k = keys.next()
            if (k.lowercase() in forbidden) return false
        }
        val version = obj.optInt("schema_version", -1)
        if (version != 1) return false

        val scale = obj.optString("key_height_scale", "standard")
        if (scale !in VALID_SCALES) return false

        val register = obj.optString("voice_register", "raw")
        if (register !in VALID_REGISTERS) return false

        val parsedSnippets = obj.optJSONArray("snippets")?.let { arr ->
            buildList {
                for (i in 0 until minOf(arr.length(), 32)) {
                    val s = arr.optString(i, "")
                    if (s.isNotBlank() && s.length <= 256) add(s)
                }
            }
        } ?: snippets

        val edit = prefs.edit()
        if (obj.has("haptics_enabled")) edit.putBoolean(KEY_HAPTICS, obj.getBoolean("haptics_enabled"))
        if (obj.has("flick_sub_labels")) edit.putBoolean(KEY_FLICK_SUB, obj.getBoolean("flick_sub_labels"))
        if (obj.has("swipe_enabled")) edit.putBoolean(KEY_SWIPE, obj.getBoolean("swipe_enabled"))
        if (obj.has("coding_row_enabled")) edit.putBoolean(KEY_CODING_ROW, obj.getBoolean("coding_row_enabled"))
        if (obj.has("clipboard_history_enabled")) {
            edit.putBoolean(KEY_CLIPBOARD_OPT_IN, obj.getBoolean("clipboard_history_enabled"))
        }
        edit.putString(KEY_HEIGHT_SCALE, scale)
        if (obj.has("voice_enabled")) edit.putBoolean(KEY_VOICE_ENABLED, obj.getBoolean("voice_enabled"))
        edit.putString(KEY_VOICE_REGISTER, register)
        if (obj.has("voice_filler_cleanup")) {
            edit.putBoolean(KEY_VOICE_FILLER, obj.getBoolean("voice_filler_cleanup"))
        }
        val snArr = JSONArray()
        parsedSnippets.forEach { snArr.put(it) }
        edit.putString(KEY_SNIPPETS, snArr.toString())
        return edit.commit()
    }

    companion object {
        private const val PREFS_NAME = "gauss_prefs"
        private const val SECRET_PREFS_NAME = "gauss_voice_api_key"
        private const val KEY_HAPTICS = "haptics_enabled"
        private const val KEY_FLICK_SUB = "flick_sub_labels"
        private const val KEY_SWIPE = "swipe_enabled"
        private const val KEY_CODING_ROW = "coding_row_enabled"
        private const val KEY_CLIPBOARD_OPT_IN = "clipboard_history_enabled"
        private const val KEY_HEIGHT_SCALE = "key_height_scale"
        private const val KEY_SNIPPETS = "snippets"
        private const val KEY_CAL_RESET_AT = "calibration_reset_at"
        private const val KEY_VOICE_ENABLED = "voice_enabled"
        private const val KEY_VOICE_REGISTER = "voice_register"
        private const val KEY_VOICE_FILLER = "voice_filler_cleanup"
        private const val KEY_ASR_URL = "asr_endpoint_url"
        private const val KEY_ASR_MODEL = "asr_model"
        private const val KEY_LLM_URL = "llm_endpoint_url"
        private const val KEY_LLM_MODEL = "llm_model"
        private const val KEY_VOICE_API_KEY = "api_key"

        const val DEFAULT_ASR_MODEL = "cohere-transcribe-2.0-nano"
        const val DEFAULT_LLM_MODEL = "local"

        private val VALID_SCALES = setOf("compact", "standard", "tall")
        private val VALID_REGISTERS = setOf("raw", "casual", "polite", "formal", "brief")
        private val LOCAL_CLEARTEXT_HOSTS = setOf("127.0.0.1", "localhost", "10.0.2.2", "192.168.240.1")

        /**
         * Allows ONLY `https://` URLs OR cleartext `http://` strictly to loopback/local host bridges.
         * Rejects arbitrary cleartext internet hosts and non-HTTP schemes.
         */
        fun isSafeVoiceEndpoint(rawUrl: String): Boolean {
            val trimmed = rawUrl.trim()
            if (trimmed.isEmpty()) return false
            val uri = runCatching { java.net.URI(trimmed) }.getOrNull() ?: return false
            val scheme = uri.scheme?.lowercase() ?: return false
            val host = uri.host?.lowercase() ?: return false
            if (host.isEmpty()) return false
            return when (scheme) {
                "https" -> true
                "http" -> host in LOCAL_CLEARTEXT_HOSTS
                else -> false
            }
        }

        fun isUserUnlocked(context: Context): Boolean {
            val um = context.getSystemService(Context.USER_SERVICE) as? UserManager
            return um?.isUserUnlocked ?: true
        }

        fun isKeyguardLocked(context: Context): Boolean {
            val km = context.getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
            return km?.isKeyguardLocked ?: false
        }

        val DEFAULT_SNIPPETS = listOf(
            "안녕하세요, ",
            "감사합니다.",
            "확인 부탁드립니다.",
            "잠시만 기다려 주세요.",
        )
    }
}
