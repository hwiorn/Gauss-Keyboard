package com.gausskeyboard

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.provider.Settings
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView

/**
 * Scrollable Light/Dark-aware Gauss Keyboard Settings & live testing host activity.
 */
class MainActivity : Activity() {
    private lateinit var prefs: GaussPrefs

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        prefs = GaussPrefs(this)

        val dark = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES
        val bgColor = Color.parseColor(if (dark) "#121316" else "#F3F4F6")
        val cardColor = Color.parseColor(if (dark) "#1E2026" else "#FFFFFF")
        val inkColor = Color.parseColor(if (dark) "#F9FAFB" else "#111827")
        val mutedColor = Color.parseColor(if (dark) "#9CA3AF" else "#4B5563")
        val accentColor = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")

        val scroll = ScrollView(this).apply { setBackgroundColor(bgColor) }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(24), dp(20), dp(32))
        }

        root.addView(
            TextView(this).apply {
                text = getString(R.string.app_name)
                setTextColor(inkColor)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 24f)
            },
        )
        root.addView(
            TextView(this).apply {
                text = "Pure-Rust offline keyboard · 43 locales · 28 layouts · Zero C++ runtime"
                setTextColor(mutedColor)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                setPadding(0, dp(4), 0, dp(16))
            },
        )

        // Quick Setup + Live Test Box
        val setupCard = makeCard(cardColor)
        val btnRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        btnRow.addView(
            makePillButton("Input Settings", accentColor, Color.WHITE) {
                startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
            },
            LinearLayout.LayoutParams(0, dp(42), 1f).apply { setMargins(0, 0, dp(6), 0) },
        )
        btnRow.addView(
            makePillButton("Switch Keyboard", accentColor, Color.WHITE) {
                val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
                imm.showInputMethodPicker()
            },
            LinearLayout.LayoutParams(0, dp(42), 1f).apply { setMargins(dp(6), 0, 0, 0) },
        )
        setupCard.addView(btnRow)

        val testInput = EditText(this).apply {
            hint = "Tap here to test Gauss Keyboard (한글 / English / 日本語)..."
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            minLines = 3
            gravity = Gravity.TOP or Gravity.START
            setPadding(dp(12), dp(12), dp(12), dp(12))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { topMargin = dp(10) }
        }
        setupCard.addView(testInput)

        val passwordInput = EditText(this).apply {
            hint = "Password test box (verifies Private mode: no mic/suggestions/clipboard)"
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            isSingleLine = true
            setPadding(dp(12), dp(10), dp(12), dp(10))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { topMargin = dp(8) }
        }
        setupCard.addView(passwordInput)

        val numberInput = EditText(this).apply {
            hint = "Number test box (verifies automatic ?123 number layer switch)"
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            inputType = InputType.TYPE_CLASS_NUMBER
            isSingleLine = true
            setPadding(dp(12), dp(10), dp(12), dp(10))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { topMargin = dp(8) }
        }
        setupCard.addView(numberInput)
        root.addView(setupCard)

        // Typing & Gesture Settings Card
        val prefsCard = makeCard(cardColor)
        prefsCard.addView(sectionTitle("Typing & Gestures", inkColor))
        prefsCard.addView(makeSwitchRow("Haptic Feedback", prefs.hapticsEnabled, inkColor) { prefs.hapticsEnabled = it })
        prefsCard.addView(makeSwitchRow("Flick Sub-Labels", prefs.flickSubLabels, inkColor) { prefs.flickSubLabels = it })
        prefsCard.addView(makeSwitchRow("Swipe / Glide Typing", prefs.swipeEnabled, inkColor) { prefs.swipeEnabled = it })
        prefsCard.addView(makeSwitchRow("Tablet Coding Row (Esc/Tab/Ctrl/Alt)", prefs.codingRowEnabled, inkColor) { prefs.codingRowEnabled = it })
        prefsCard.addView(
            makeSwitchRow("Clipboard History (Opt-In)", prefs.clipboardHistoryEnabled, inkColor) {
                prefs.clipboardHistoryEnabled = it
            },
        )

        // Key Height Scale
        prefsCard.addView(sectionTitle("Key Height", inkColor))
        val heightRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val heightStatus = TextView(this).apply {
            text = "Current: ${prefs.keyHeightScale}"
            setTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(0, dp(4), 0, dp(8))
        }
        for ((id, label) in listOf("compact" to "Compact", "standard" to "Standard", "tall" to "Tall")) {
            heightRow.addView(
                makePillButton(label, if (prefs.keyHeightScale == id) accentColor else Color.parseColor(if (dark) "#2C2C2E" else "#E5E7EB"), if (prefs.keyHeightScale == id) Color.WHITE else inkColor) {
                    prefs.keyHeightScale = id
                    heightStatus.text = "Current: $id (re-open keyboard to apply)"
                },
                LinearLayout.LayoutParams(0, dp(38), 1f).apply { setMargins(dp(3), 0, dp(3), 0) },
            )
        }
        prefsCard.addView(heightRow)
        prefsCard.addView(heightStatus)

        // Calibration Reset
        val calStatus = TextView(this).apply {
            setTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        }
        prefsCard.addView(
            makePillButton("Reset Touch Calibration", Color.parseColor(if (dark) "#3A2525" else "#FEE2E2"), Color.parseColor(if (dark) "#FCA5A5" else "#B91C1C")) {
                prefs.markCalibrationReset()
                calStatus.text = "Touch calibration reset queued for next keyboard focus."
            }.apply {
                layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(40)).apply {
                    topMargin = dp(6)
                }
            },
        )
        prefsCard.addView(calStatus)
        root.addView(prefsCard)

        // Voice Input & Gauss Register Card
        val voiceCard = makeCard(cardColor)
        voiceCard.addView(sectionTitle("Voice Input & Gauss Register", inkColor))
        voiceCard.addView(
            makeSwitchRow("Voice Input (Master Switch)", prefs.voiceEnabled, inkColor) {
                prefs.voiceEnabled = it
            },
        )
        voiceCard.addView(
            makeSwitchRow("Offline Filler Cleanup (어…/음…)", prefs.voiceFillerCleanup, inkColor) {
                prefs.voiceFillerCleanup = it
            },
        )
        val permGranted = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        val permStatus = TextView(this).apply {
            text = if (permGranted) "Microphone permission: Granted" else "Microphone permission: Required for dictation"
            setTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(0, dp(2), 0, dp(6))
        }
        voiceCard.addView(
            makePillButton(
                if (permGranted) "Microphone Permission Granted" else "Grant Microphone Permission",
                accentColor,
                Color.WHITE,
            ) {
                requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQ_RECORD_AUDIO)
            }.apply {
                layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(38)).apply {
                    bottomMargin = dp(4)
                }
            },
        )
        voiceCard.addView(permStatus)

        voiceCard.addView(sectionTitle("Default Voice Register", inkColor))
        val regStatus = TextView(this).apply {
            text = "Current: ${prefs.voiceRegister}"
            setTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(0, dp(4), 0, dp(4))
        }
        val regRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val regOptions = listOf(
            "raw" to "원문",
            "polite" to "해요",
            "formal" to "합쇼",
            "brief" to "보고",
            "casual" to "반말",
        )
        for ((id, label) in regOptions) {
            val active = prefs.voiceRegister == id
            regRow.addView(
                makePillButton(
                    label,
                    if (active) accentColor else Color.parseColor(if (dark) "#2C2C2E" else "#E5E7EB"),
                    if (active) Color.WHITE else inkColor,
                ) {
                    prefs.voiceRegister = id
                    regStatus.text = "Current: $id ($label)"
                },
                LinearLayout.LayoutParams(0, dp(36), 1f).apply { setMargins(dp(2), 0, dp(2), 0) },
            )
        }
        voiceCard.addView(regRow)
        voiceCard.addView(regStatus)

        // Local / BYOK ASR & Optional LLM Endpoints (never exported)
        voiceCard.addView(sectionTitle("Local / BYOK Voice Endpoints (Optional)", inkColor))
        val asrUrlInput = EditText(this).apply {
            hint = "Local / BYOK ASR URL (e.g. http://192.168.240.1:8080/v1/audio/transcriptions)"
            setText(prefs.asrEndpointUrl)
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            isSingleLine = true
        }
        val llmUrlInput = EditText(this).apply {
            hint = "Local / BYOK LLM URL (optional, /v1/chat/completions)"
            setText(prefs.llmEndpointUrl)
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            isSingleLine = true
        }
        val apiKeyInput = EditText(this).apply {
            hint = "API Key (optional, stored locally & never exported)"
            setText(prefs.voiceApiKey)
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            isSingleLine = true
        }
        val endpointStatus = TextView(this).apply {
            setTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setPadding(0, dp(4), 0, 0)
        }
        voiceCard.addView(asrUrlInput)
        voiceCard.addView(llmUrlInput)
        voiceCard.addView(apiKeyInput)
        voiceCard.addView(
            makePillButton("Save Voice Endpoint Settings", accentColor, Color.WHITE) {
                val asr = asrUrlInput.text.toString().trim()
                val llm = llmUrlInput.text.toString().trim()
                if (asr.isNotEmpty() && !GaussPrefs.isSafeVoiceEndpoint(asr)) {
                    endpointStatus.text = "Rejected ASR URL: use https:// or local loopback/host IP only."
                    return@makePillButton
                }
                if (llm.isNotEmpty() && !GaussPrefs.isSafeVoiceEndpoint(llm)) {
                    endpointStatus.text = "Rejected LLM URL: use https:// or local loopback/host IP only."
                    return@makePillButton
                }
                prefs.asrEndpointUrl = asr
                prefs.llmEndpointUrl = llm
                prefs.voiceApiKey = apiKeyInput.text.toString().trim()
                endpointStatus.text = "Saved locally (never included in JSON backup export)."
            }.apply {
                layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(38)).apply {
                    topMargin = dp(6)
                }
            },
        )
        voiceCard.addView(endpointStatus)
        root.addView(voiceCard)

        // Secret-Free Backup Export / Import Card
        val backupCard = makeCard(cardColor)
        backupCard.addView(sectionTitle("Backup & Restore (Secret-Free JSON)", inkColor))
        val jsonBox = EditText(this).apply {
            hint = "Exported JSON appears here, or paste JSON to import..."
            setTextColor(inkColor)
            setHintTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            minLines = 4
            gravity = Gravity.TOP or Gravity.START
        }
        val backupStatus = TextView(this).apply {
            setTextColor(mutedColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        }
        val backupRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        backupRow.addView(
            makePillButton("Export JSON", accentColor, Color.WHITE) {
                jsonBox.setText(prefs.exportJson())
                backupStatus.text = "Exported secret-free settings JSON."
            },
            LinearLayout.LayoutParams(0, dp(38), 1f).apply { setMargins(0, 0, dp(6), 0) },
        )
        backupRow.addView(
            makePillButton("Import JSON", Color.parseColor(if (dark) "#2C2C2E" else "#E5E7EB"), inkColor) {
                val ok = prefs.importJson(jsonBox.text.toString())
                backupStatus.text = if (ok) {
                    "Settings imported cleanly."
                } else {
                    "Import rejected (invalid schema or forbidden secret field); existing settings intact."
                }
            },
            LinearLayout.LayoutParams(0, dp(38), 1f).apply { setMargins(dp(6), 0, 0, 0) },
        )
        backupCard.addView(backupRow)
        backupCard.addView(jsonBox)
        backupCard.addView(backupStatus)
        root.addView(backupCard)

        scroll.addView(root)
        setContentView(scroll)
    }

    private fun makeCard(bgColor: Int): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(10).toFloat()
            setColor(bgColor)
        }
        setPadding(dp(14), dp(14), dp(14), dp(14))
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            LinearLayout.LayoutParams.WRAP_CONTENT,
        ).apply { bottomMargin = dp(14) }
    }

    private fun sectionTitle(title: String, color: Int): TextView = TextView(this).apply {
        text = title
        setTextColor(color)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        setPadding(0, dp(4), 0, dp(8))
    }

    private fun makeSwitchRow(label: String, initial: Boolean, inkColor: Int, onChange: (Boolean) -> Unit): Switch =
        Switch(this).apply {
            text = label
            isChecked = initial
            setTextColor(inkColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            setPadding(0, dp(6), 0, dp(6))
            setOnCheckedChangeListener { _, checked -> onChange(checked) }
        }

    private fun makePillButton(label: String, bg: Int, fg: Int, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fg)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                cornerRadius = dp(8).toFloat()
                setColor(bg)
            }
            stateListAnimator = null
            setOnClickListener { onClick() }
        }

    private fun dp(v: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()

    companion object {
        private const val REQ_RECORD_AUDIO = 101
    }
}
