package com.gausskeyboard

import android.inputmethodservice.InputMethodService
import android.text.InputType
import android.view.View
import android.view.inputmethod.EditorInfo
import org.json.JSONObject

/**
 * Thin Kotlin InputMethodService bridging Android InputConnection to the pure-Rust
 * Gauss mobile core (libgauss_mobile_ffi.so). Zero C++ runtime required.
 */
class GaussInputMethodService : InputMethodService() {
    private var engineHandle: Long = 0L

    override fun onCreate() {
        super.onCreate()
        engineHandle = GaussNative.create()
    }

    override fun onDestroy() {
        if (engineHandle != 0L) {
            GaussNative.destroy(engineHandle)
            engineHandle = 0L
        }
        super.onDestroy()
    }

    override fun onCreateInputView(): View {
        return View(this)
    }

    override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        if (engineHandle == 0L || info == null) return

        val inputClass = info.inputType and InputType.TYPE_MASK_CLASS
        val variation = info.inputType and InputType.TYPE_MASK_VARIATION
        val isPassword = inputClass == InputType.TYPE_CLASS_TEXT && (
            variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
            ) || (
            inputClass == InputType.TYPE_CLASS_NUMBER &&
                variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            )
        val noLearning = (info.imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0

        GaussNative.setSensitive(engineHandle, isPassword || noLearning)

        val category = when {
            inputClass == InputType.TYPE_CLASS_NUMBER || inputClass == InputType.TYPE_CLASS_PHONE -> "number"
            variation == InputType.TYPE_TEXT_VARIATION_URI -> "url"
            variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> "email"
            else -> "text"
        }
        GaussNative.setCategory(engineHandle, category)
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        if (engineHandle != 0L) {
            GaussNative.reset(engineHandle)
        }
        super.onFinishInputView(finishingInput)
    }

    fun onTap(x: Float, y: Float, width: Float, height: Float) {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.tap(engineHandle, x, y, width, height))
    }

    fun onKey(key: String) {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.key(engineHandle, key))
    }

    fun onBackspace() {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.backspace(engineHandle))
    }

    fun onCommit() {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.commit(engineHandle))
    }

    private fun applyEvent(json: String?) {
        val ic = currentInputConnection ?: return
        if (json.isNullOrEmpty()) return
        val obj = JSONObject(json)
        val commit = obj.optString("commit", "")
        val preedit = obj.optString("preedit", "")
        val backspace = obj.optBoolean("backspace", false)

        if (backspace) {
            ic.deleteSurroundingText(1, 0)
        }
        if (commit.isNotEmpty()) {
            ic.commitText(commit, 1)
        }
        if (preedit.isNotEmpty()) {
            ic.setComposingText(preedit, 1)
        } else if (commit.isNotEmpty() || backspace) {
            ic.finishComposingText()
        }
    }
}

/** Native bridge matching crates/gauss-mobile-ffi C-ABI (gauss_mobile_*). */
object GaussNative {
    init {
        System.loadLibrary("gauss_mobile_ffi")
    }

    external fun create(): Long
    external fun destroy(handle: Long)
    external fun setLocale(handle: Long, locale: String): Boolean
    external fun setSensitive(handle: Long, sensitive: Boolean)
    external fun setCategory(handle: Long, category: String)
    external fun tap(handle: Long, x: Float, y: Float, width: Float, height: Float): String?
    external fun key(handle: Long, key: String): String?
    external fun backspace(handle: Long): String?
    external fun commit(handle: Long): String?
    external fun reset(handle: Long)
}
