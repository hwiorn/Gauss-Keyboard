package com.gausskeyboard

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.view.Gravity
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Minimal launcher activity for enabling, selecting, and testing Gauss Keyboard
 * directly on Android devices and Waydroid.
 */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(40, 48, 40, 40)
            gravity = Gravity.TOP
        }

        val title = TextView(this).apply {
            text = getString(R.string.app_name)
            textSize = 24f
            setPadding(0, 0, 0, 12)
        }

        val subtitle = TextView(this).apply {
            text = "Pure-Rust offline keyboard (zero C++ runtime, 16 KB aligned).\n" +
                "1. Enable Gauss Keyboard in Android Input Settings.\n" +
                "2. Select Gauss Keyboard from the IME picker.\n" +
                "3. Tap the test box below to type."
            textSize = 14f
            setPadding(0, 0, 0, 24)
        }

        val enableButton = Button(this).apply {
            text = "Open Input Method Settings"
            setOnClickListener {
                startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
            }
        }

        val pickerButton = Button(this).apply {
            text = "Switch Keyboard (IME Picker)"
            setOnClickListener {
                val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
                imm.showInputMethodPicker()
            }
        }

        val testInput = EditText(this).apply {
            hint = "Tap here to test Gauss Keyboard (한글 / English / 日本語)..."
            minLines = 3
            gravity = Gravity.TOP or Gravity.START
            setPadding(24, 24, 24, 24)
        }

        root.addView(title)
        root.addView(subtitle)
        root.addView(enableButton)
        root.addView(pickerButton)
        root.addView(testInput)
        setContentView(root)
    }
}
