package com.gausskeyboard

import android.graphics.Color
import android.inputmethodservice.InputMethodService
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/**
 * Thin Kotlin InputMethodService bridging Android InputConnection to the pure-Rust
 * Gauss mobile core (libgauss_mobile_ffi.so). Zero C++ runtime required.
 */
class GaussInputMethodService : InputMethodService() {
    private data class ModeSpec(
        val label: String,
        val locale: String,
        val layout: String,
    )

    private val modes = listOf(
        ModeSpec("한글 두벌식", "ko", "dubeolsik"),
        ModeSpec("천지인", "ko", "cheonjiin"),
        ModeSpec("OpenMoa", "ko", "openmoa"),
        ModeSpec("English", "en", "dubeolsik"),
        ModeSpec("日本語", "ja", "dubeolsik"),
    )

    private var engineHandle: Long = 0L
    private var modeIndex: Int = 0
    private var shiftActive: Boolean = false
    private var isSensitiveField: Boolean = false

    private var rootLayout: LinearLayout? = null
    private var keysContainer: LinearLayout? = null
    private var suggestionBar: LinearLayout? = null
    private var modeStatusLabel: TextView? = null

    override fun onCreate() {
        super.onCreate()
        engineHandle = GaussNative.create()
        applyCurrentMode()
    }

    override fun onDestroy() {
        if (engineHandle != 0L) {
            GaussNative.destroy(engineHandle)
            engineHandle = 0L
        }
        super.onDestroy()
    }

    override fun onCreateInputView(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#181A1F"))
            setPadding(dp(4), dp(6), dp(4), dp(8))
        }

        // Top mode-switcher bar
        val modeBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        modes.forEachIndexed { idx, spec ->
            val btn = makeKeyButton(spec.label, bg = "#262A33", textSp = 12f) {
                if (engineHandle != 0L) {
                    applyEvent(GaussNative.commit(engineHandle))
                }
                modeIndex = idx
                shiftActive = false
                applyCurrentMode()
                rebuildKeyRows()
            }
            modeBar.addView(btn, weightedParams(1f, dp(34)))
        }
        root.addView(modeBar)

        // Suggestion & status bar
        val suggBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(4), dp(4), dp(4), dp(4))
        }
        val status = TextView(this).apply {
            setTextColor(Color.parseColor("#AAB2C0"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            text = modes[modeIndex].label
        }
        suggBar.addView(status)
        root.addView(suggBar)

        val keysBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }
        root.addView(keysBox)

        rootLayout = root
        suggestionBar = suggBar
        modeStatusLabel = status
        keysContainer = keysBox

        rebuildKeyRows()
        return root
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

        isSensitiveField = isPassword || noLearning
        GaussNative.setSensitive(engineHandle, isSensitiveField)

        val category = when {
            inputClass == InputType.TYPE_CLASS_NUMBER || inputClass == InputType.TYPE_CLASS_PHONE -> "number"
            variation == InputType.TYPE_TEXT_VARIATION_URI -> "url"
            variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> "email"
            else -> "text"
        }
        GaussNative.setCategory(engineHandle, category)
        applyCurrentMode()
        updateSuggestions(emptyList(), "")
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        if (engineHandle != 0L) {
            GaussNative.reset(engineHandle)
        }
        shiftActive = false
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

    private fun applyCurrentMode() {
        if (engineHandle == 0L) return
        val spec = modes[modeIndex]
        GaussNative.setLocale(engineHandle, spec.locale)
        GaussNative.setLayout(engineHandle, spec.layout)
        modeStatusLabel?.text = if (isSensitiveField) "${spec.label} · Private" else spec.label
    }

    private fun rebuildKeyRows() {
        val container = keysContainer ?: return
        container.removeAllViews()
        val spec = modes[modeIndex]

        if (spec.layout == "cheonjiin") {
            val rows = listOf(
                listOf("1" to "ㅣ", "2" to "ㆍ", "3" to "ㅡ"),
                listOf("4" to "ㄱㅋ", "5" to "ㄴㄹ", "6" to "ㄷㅌ"),
                listOf("7" to "ㅂㅍ", "8" to "ㅅㅎ", "9" to "ㅈㅊ"),
            )
            for (row in rows) {
                val line = newRow()
                for ((token, label) in row) {
                    line.addView(
                        makeKeyButton(label) { onKey(token) },
                        weightedParams(1f, dp(48)),
                    )
                }
                container.addView(line)
            }
            val bottom = newRow()
            bottom.addView(makeKeyButton("⌫", bg = "#343946") { onBackspace() }, weightedParams(1f, dp(48)))
            bottom.addView(makeKeyButton("ㅇㅁ") { onKey("0") }, weightedParams(1f, dp(48)))
            bottom.addView(makeKeyButton("Space", bg = "#2B303B") { onKey(" ") }, weightedParams(1.2f, dp(48)))
            bottom.addView(makeKeyButton("↵", bg = "#2D5BFF") { sendEnter() }, weightedParams(1f, dp(48)))
            container.addView(bottom)
            return
        }

        if (spec.layout == "openmoa") {
            val moaRow = newRow()
            val dirs = listOf(
                ">" to "ㅏ >",
                "<" to "ㅓ <",
                "^" to "ㅗ ^",
                "_" to "ㅜ _",
                "3" to "ㅡ 3",
                "1" to "ㅣ 1",
            )
            for ((tok, lbl) in dirs) {
                moaRow.addView(
                    makeKeyButton(lbl, bg = "#27344D", textSp = 13f) { onKey(tok) },
                    weightedParams(1f, dp(40)),
                )
            }
            container.addView(moaRow)
        }

        val qwertyRows = listOf("qwertyuiop", "asdfghjkl", "zxcvbnm")
        val koLabels = mapOf(
            'q' to "ㅂ", 'w' to "ㅈ", 'e' to "ㄷ", 'r' to "ㄱ", 't' to "ㅅ",
            'y' to "ㅛ", 'u' to "ㅕ", 'i' to "ㅑ", 'o' to "ㅐ", 'p' to "ㅔ",
            'a' to "ㅁ", 's' to "ㄴ", 'd' to "ㅇ", 'f' to "ㄹ", 'g' to "ㅎ",
            'h' to "ㅗ", 'j' to "ㅓ", 'k' to "ㅏ", 'l' to "ㅣ",
            'z' to "ㅋ", 'x' to "ㅌ", 'c' to "ㅊ", 'v' to "ㅍ", 'b' to "ㅠ",
            'n' to "ㅜ", 'm' to "ㅡ",
        )
        val koShiftLabels = mapOf(
            'q' to "ㅃ", 'w' to "ㅉ", 'e' to "ㄸ", 'r' to "ㄲ", 't' to "ㅆ",
            'o' to "ㅒ", 'p' to "ㅖ",
        )

        qwertyRows.forEachIndexed { rowIdx, rowChars ->
            val line = newRow()
            if (rowIdx == 2) {
                val shiftBg = if (shiftActive) "#2D5BFF" else "#343946"
                line.addView(
                    makeKeyButton("⇧", bg = shiftBg) {
                        shiftActive = !shiftActive
                        rebuildKeyRows()
                    },
                    weightedParams(1.4f, dp(46)),
                )
            }
            for (ch in rowChars) {
                val display = when {
                    spec.locale == "ko" && shiftActive -> koShiftLabels[ch] ?: koLabels[ch] ?: ch.uppercase()
                    spec.locale == "ko" -> koLabels[ch] ?: ch.toString()
                    shiftActive -> ch.uppercase()
                    else -> ch.toString()
                }
                line.addView(
                    makeKeyButton(display) {
                        val send = if (shiftActive) ch.uppercase() else ch.toString()
                        onKey(send)
                        if (shiftActive) {
                            shiftActive = false
                            rebuildKeyRows()
                        }
                    },
                    weightedParams(1f, dp(46)),
                )
            }
            if (rowIdx == 2) {
                line.addView(
                    makeKeyButton("⌫", bg = "#343946") { onBackspace() },
                    weightedParams(1.4f, dp(46)),
                )
            }
            container.addView(line)
        }

        val bottom = newRow()
        bottom.addView(
            makeKeyButton("🌐", bg = "#343946") {
                onCommit()
                modeIndex = (modeIndex + 1) % modes.size
                shiftActive = false
                applyCurrentMode()
                rebuildKeyRows()
            },
            weightedParams(1.2f, dp(46)),
        )
        bottom.addView(
            makeKeyButton("Space", bg = "#2B303B") { onKey(" ") },
            weightedParams(4.0f, dp(46)),
        )
        bottom.addView(
            makeKeyButton("↵", bg = "#2D5BFF") { sendEnter() },
            weightedParams(1.4f, dp(46)),
        )
        container.addView(bottom)
    }

    private fun sendEnter() {
        onCommit()
        val ic = currentInputConnection ?: return
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER))
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER))
    }

    private fun applyEvent(json: String?) {
        val ic = currentInputConnection ?: return
        if (json.isNullOrEmpty()) return
        val obj = JSONObject(json)
        val commit = obj.optString("commit", "")
        val preedit = obj.optString("preedit", "")
        val backspace = obj.optBoolean("backspace", false)
        val suggArray = obj.optJSONArray("suggestions")
        val suggestions = buildList {
            if (suggArray != null && !isSensitiveField) {
                for (i in 0 until minOf(suggArray.length(), 4)) {
                    val item = suggArray.optString(i, "")
                    if (item.isNotEmpty()) add(item)
                }
            }
        }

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
        updateSuggestions(suggestions, preedit)
    }

    private fun updateSuggestions(suggestions: List<String>, preedit: String) {
        val bar = suggestionBar ?: return
        bar.removeAllViews()
        if (suggestions.isEmpty()) {
            val status = modeStatusLabel ?: TextView(this)
            val spec = modes[modeIndex]
            status.text = when {
                isSensitiveField -> "${spec.label} · Private"
                preedit.isNotEmpty() -> "${spec.label} · $preedit"
                else -> spec.label
            }
            bar.addView(status)
            return
        }
        for (cand in suggestions) {
            val pill = makeKeyButton(cand, bg = "#283042", textSp = 13f) {
                val ic = currentInputConnection ?: return@makeKeyButton
                if (engineHandle != 0L) {
                    GaussNative.reset(engineHandle)
                }
                ic.commitText(cand, 1)
                ic.finishComposingText()
                updateSuggestions(emptyList(), "")
            }
            bar.addView(pill, weightedParams(1f, dp(32)))
        }
    }

    private fun newRow(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER
    }

    private fun makeKeyButton(
        label: String,
        bg: String = "#2A2E37",
        textSp: Float = 15f,
        onClick: () -> Unit,
    ): Button = Button(this).apply {
        text = label
        isAllCaps = false
        setTextColor(Color.WHITE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, textSp)
        setBackgroundColor(Color.parseColor(bg))
        setPadding(dp(2), dp(2), dp(2), dp(2))
        minimumWidth = 0
        minimumHeight = 0
        setOnClickListener { onClick() }
    }

    private fun weightedParams(weight: Float, heightPx: Int): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(0, heightPx, weight).apply {
            setMargins(dp(2), dp(2), dp(2), dp(2))
        }

    private fun dp(v: Int): Int =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            v.toFloat(),
            resources.displayMetrics,
        ).toInt()
}

/** Native bridge matching crates/gauss-mobile-ffi JNI symbols (Java_com_gausskeyboard_GaussNative_*). */
object GaussNative {
    init {
        System.loadLibrary("gauss_mobile_ffi")
    }

    external fun create(): Long
    external fun destroy(handle: Long)
    external fun setLocale(handle: Long, locale: String): Boolean
    external fun setLayout(handle: Long, layout: String): Boolean
    external fun setSensitive(handle: Long, sensitive: Boolean)
    external fun setCategory(handle: Long, category: String)
    external fun tap(handle: Long, x: Float, y: Float, width: Float, height: Float): String?
    external fun key(handle: Long, key: String): String?
    external fun backspace(handle: Long): String?
    external fun commit(handle: Long): String?
    external fun reset(handle: Long)
}
