package com.gausskeyboard

import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.inputmethodservice.InputMethodService
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.min

/**
 * Responsive Android InputMethodService backed by pure-Rust libgauss_mobile_ffi.so
 * and the iOS/iPadOS-grade GaussKeyboardView Canvas surface.
 * Includes Phase 2: offline personal persistence, GaussPrefs, per-app profiles,
 * opt-in privacy-aware ClipboardManager, and inline Emoji/Snippets/Clipboard drawer.
 */
class GaussInputMethodService :
    InputMethodService(),
    GaussKeyboardView.Listener,
    GaussVoiceController.Listener {
    private data class LocaleEntry(val id: String, val name: String, val rtl: Boolean, val mode: String)
    private data class LayoutEntry(val id: String, val name: String, val category: String)
    private data class ClipItem(val text: String, var pinned: Boolean = false)

    private enum class LayoutPosture { DOCKED, SPLIT, ONE_HAND_LEFT, ONE_HAND_RIGHT }
    private enum class DrawerMode { NONE, LOCALES, LAYOUTS, TOOLS }
    private enum class ToolsTab { EMOJI, SNIPPETS, CLIPBOARD }

    private lateinit var prefs: GaussPrefs
    private lateinit var voiceController: GaussVoiceController
    private var clipboardManager: ClipboardManager? = null
    private val clipHistory = mutableListOf<ClipItem>()
    private var lastCalibrationResetAt: Long = 0L

    private var voiceStage: GaussVoiceController.Stage = GaussVoiceController.Stage.IDLE
    private var voiceRmsLevel: Int = 0
    private var voiceRegisterOverride: String? = null
    private var voiceSnapshotRegister: String? = null
    private var lastVoiceStyledText: String? = null
    private var lastVoiceRawText: String? = null

    private var engineHandle: Long = 0L
    private var locales: List<LocaleEntry> = emptyList()
    private var layouts: List<LayoutEntry> = emptyList()

    private var currentLocale: String = "ko"
    private var previousLocale: String = "en"
    private var currentLayout: String = "dubeolsik"
    private var shiftState: GaussKeyboardView.ShiftState = GaussKeyboardView.ShiftState.OFF
    private var symbolLayer: GaussKeyboardView.SymbolLayer = GaussKeyboardView.SymbolLayer.ALPHA
    private var ctrlActive: Boolean = false
    private var altActive: Boolean = false
    private var isSensitiveField: Boolean = false
    private var isLockedDevice: Boolean = false
    private var isCodingApp: Boolean = false
    private var posture: LayoutPosture = LayoutPosture.DOCKED
    private var drawerMode: DrawerMode = DrawerMode.NONE
    private var toolsTab: ToolsTab = ToolsTab.EMOJI
    private var activeSuggestions: List<String> = emptyList()
    private var statusOverride: String = ""

    private var rootLayout: LinearLayout? = null
    private var accessoryBar: LinearLayout? = null
    private var codingWrapper: LinearLayout? = null
    private var codingStrip: LinearLayout? = null
    private var drawerContainer: LinearLayout? = null
    private var keyboardView: GaussKeyboardView? = null

    private val clipListener = ClipboardManager.OnPrimaryClipChangedListener {
        if (!::prefs.isInitialized || !prefs.clipboardHistoryEnabled || isSensitiveField) return@OnPrimaryClipChangedListener
        val cm = clipboardManager ?: return@OnPrimaryClipChangedListener
        val clip = cm.primaryClip ?: return@OnPrimaryClipChangedListener
        if (clip.itemCount == 0) return@OnPrimaryClipChangedListener
        val extras = clip.description.extras
        if (extras != null && extras.getBoolean("android.content.extra.IS_SENSITIVE", false)) {
            return@OnPrimaryClipChangedListener
        }
        val text = clip.getItemAt(0).coerceToText(this)?.toString()?.trim().orEmpty()
        if (text.isEmpty() || text.length > 512) return@OnPrimaryClipChangedListener
        val existing = clipHistory.indexOfFirst { it.text == text }
        if (existing >= 0) {
            val item = clipHistory.removeAt(existing)
            clipHistory.add(0, item)
        } else {
            clipHistory.add(0, ClipItem(text))
            while (clipHistory.size > 20) {
                val dropIdx = clipHistory.indexOfLast { !it.pinned }
                if (dropIdx >= 0) clipHistory.removeAt(dropIdx) else break
            }
        }
        if (drawerMode == DrawerMode.TOOLS && toolsTab == ToolsTab.CLIPBOARD) {
            rebuildDrawer()
        }
    }

    /** Never cover the underlying app with Android's fullscreen extract EditText box. */
    override fun onEvaluateFullscreenMode(): Boolean = false

    override fun onCreate() {
        super.onCreate()
        prefs = GaussPrefs(this)
        voiceController = GaussVoiceController(this, this)
        lastCalibrationResetAt = prefs.calibrationResetAt
        engineHandle = GaussNative.create()
        if (engineHandle != 0L && GaussPrefs.isUserUnlocked(this)) {
            runCatching { GaussNative.setDataDir(engineHandle, filesDir.absolutePath) }
        }
        loadCatalogs()
        applyActiveLocaleAndLayout()

        clipboardManager = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        clipboardManager?.addPrimaryClipChangedListener(clipListener)
    }

    override fun onDestroy() {
        if (::voiceController.isInitialized) voiceController.cancel()
        clipboardManager?.removePrimaryClipChangedListener(clipListener)
        if (engineHandle != 0L) {
            GaussNative.destroy(engineHandle)
            engineHandle = 0L
        }
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        rebuildAll()
    }

    private fun isDarkTheme(): Boolean =
        (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES

    override fun onCreateInputView(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
        }

        val accWrap = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_HORIZONTAL
        }
        val accBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(8), dp(5), dp(8), dp(4))
        }
        accWrap.addView(accBar)

        val codWrap = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_HORIZONTAL
        }
        val coding = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(6), dp(3), dp(6), dp(3))
        }
        codWrap.addView(coding)

        val drawer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        val kbd = GaussKeyboardView(this).apply {
            listener = this@GaussInputMethodService
        }

        root.addView(accWrap, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        root.addView(codWrap, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        root.addView(drawer, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        root.addView(kbd, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        rootLayout = root
        accessoryBar = accBar
        codingWrapper = codWrap
        codingStrip = coding
        drawerContainer = drawer
        keyboardView = kbd

        rebuildAll()
        return root
    }

    override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        if (engineHandle == 0L || info == null) return

        // Sync pending calibration reset triggered from Settings
        if (prefs.calibrationResetAt > lastCalibrationResetAt) {
            GaussNative.resetCalibration(engineHandle)
            lastCalibrationResetAt = prefs.calibrationResetAt
        }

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
        val locked = !GaussPrefs.isUserUnlocked(this) || GaussPrefs.isKeyguardLocked(this)

        isLockedDevice = locked
        isSensitiveField = isPassword || noLearning || locked
        GaussNative.setSensitive(engineHandle, isSensitiveField)

        val pkg = info.packageName?.lowercase().orEmpty()
        isCodingApp = !locked && CODING_PACKAGES.any { pkg.contains(it) }
        val category = when {
            isCodingApp -> "coding"
            inputClass == InputType.TYPE_CLASS_NUMBER || inputClass == InputType.TYPE_CLASS_PHONE -> "number"
            variation == InputType.TYPE_TEXT_VARIATION_URI -> "url"
            variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> "email"
            !locked && MAIL_PACKAGES.any { pkg.contains(it) } -> "mail"
            !locked && CHAT_PACKAGES.any { pkg.contains(it) } -> "chat"
            else -> "text"
        }
        GaussNative.setCategory(engineHandle, category)
        symbolLayer = if (inputClass == InputType.TYPE_CLASS_NUMBER || inputClass == InputType.TYPE_CLASS_PHONE) {
            GaussKeyboardView.SymbolLayer.NUM_SYM
        } else {
            GaussKeyboardView.SymbolLayer.ALPHA
        }
        activeSuggestions = emptyList()
        statusOverride = ""
        clearVoiceRevertState()
        if (isSensitiveField || !prefs.voiceEnabled) {
            if (::voiceController.isInitialized) voiceController.cancel()
            voiceStage = GaussVoiceController.Stage.IDLE
            voiceRmsLevel = 0
            voiceRegisterOverride = null
            voiceSnapshotRegister = null
        }
        if (isSensitiveField && drawerMode == DrawerMode.TOOLS && toolsTab == ToolsTab.CLIPBOARD) {
            drawerMode = DrawerMode.NONE
        }
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        if (::voiceController.isInitialized) voiceController.cancel()
        voiceStage = GaussVoiceController.Stage.IDLE
        voiceRmsLevel = 0
        voiceRegisterOverride = null
        voiceSnapshotRegister = null
        clearVoiceRevertState()
        if (engineHandle != 0L) GaussNative.reset(engineHandle)
        shiftState = GaussKeyboardView.ShiftState.OFF
        symbolLayer = GaussKeyboardView.SymbolLayer.ALPHA
        ctrlActive = false
        altActive = false
        drawerMode = DrawerMode.NONE
        activeSuggestions = emptyList()
        statusOverride = ""
        super.onFinishInputView(finishingInput)
    }

    // --- GaussKeyboardView.Listener ---

    override fun onKeyToken(token: String) {
        if (engineHandle == 0L) return
        if (ctrlActive || altActive) {
            val ch = token.firstOrNull()?.uppercaseChar()
            val code = if (ch != null && ch in 'A'..'Z') KeyEvent.KEYCODE_A + (ch - 'A') else 0
            if (code != 0) {
                sendMetaKey(code)
                return
            }
        }
        applyEvent(GaussNative.key(engineHandle, token))
        if (shiftState == GaussKeyboardView.ShiftState.ONCE) {
            shiftState = GaussKeyboardView.ShiftState.OFF
            refreshKeyboardSurface()
        }
    }

    override fun onLiteralText(text: String) {
        clearVoiceRevertState()
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        currentInputConnection?.commitText(text, 1)
    }

    override fun onSwipe(path: String) {
        if (engineHandle == 0L || !prefs.swipeEnabled) return
        applyEvent(GaussNative.swipe(engineHandle, path))
    }

    override fun onOpenMoaDrag(consonant: String, dirs: String) {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.openmoaDrag(engineHandle, consonant, dirs))
    }

    override fun onBackspace() {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.backspace(engineHandle))
    }

    override fun onDeleteWords(count: Int) {
        val ic = currentInputConnection ?: return
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        val before = ic.getTextBeforeCursor(256, 0)?.toString() ?: return
        if (before.isEmpty()) return
        var idx = before.length
        var remaining = count
        while (remaining > 0 && idx > 0) {
            while (idx > 0 && before[idx - 1].isWhitespace()) idx--
            while (idx > 0 && !before[idx - 1].isWhitespace()) idx--
            remaining--
        }
        val deleteLen = before.length - idx
        if (deleteLen > 0) ic.deleteSurroundingText(deleteLen, 0)
    }

    override fun onDeletePreview(count: Int) {
        statusOverride = if (count > 0) "단어 ${count}개 삭제 (오른쪽으로 밀면 취소)" else ""
        rebuildAccessoryBar()
    }

    override fun onCursorMove(dxSteps: Int, selecting: Boolean) {
        val ic = currentInputConnection ?: return
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        val keyCode = if (dxSteps < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT
        val meta = if (selecting) KeyEvent.META_SHIFT_ON else 0
        repeat(kotlin.math.abs(dxSteps).coerceAtMost(16)) {
            ic.sendKeyEvent(KeyEvent(0, 0, KeyEvent.ACTION_DOWN, keyCode, 0, meta))
            ic.sendKeyEvent(KeyEvent(0, 0, KeyEvent.ACTION_UP, keyCode, 0, meta))
        }
    }

    override fun onShiftChanged(state: GaussKeyboardView.ShiftState) {
        shiftState = state
        refreshKeyboardSurface()
    }

    override fun onSymbolLayerChanged(layer: GaussKeyboardView.SymbolLayer) {
        symbolLayer = layer
        refreshKeyboardSurface()
    }

    override fun onGlobeTap() {
        val target = if (previousLocale != currentLocale) previousLocale else if (currentLocale == "ko") "en" else "ko"
        switchLocale(target)
    }

    override fun onGlobeLongPress() {
        drawerMode = DrawerMode.LOCALES
        rebuildAll()
    }

    override fun onEnter() {
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        val ic = currentInputConnection ?: return
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER))
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER))
    }

    override fun onDismissKeyboard() {
        requestHideSelf(0)
    }

    // --- Catalog & State ---

    private fun currentSizeTier(): GaussKeyboardView.SizeTier {
        val widthDp = resources.configuration.screenWidthDp
        return when {
            widthDp >= 840 -> GaussKeyboardView.SizeTier.TABLET
            widthDp >= 600 -> GaussKeyboardView.SizeTier.MEDIUM
            else -> GaussKeyboardView.SizeTier.PHONE
        }
    }

    private fun ergonomicBarWidthPx(): Int {
        val screenPx = resources.displayMetrics.widthPixels
        return if (currentSizeTier() == GaussKeyboardView.SizeTier.TABLET) {
            min(screenPx, dp(980))
        } else {
            LinearLayout.LayoutParams.MATCH_PARENT
        }
    }

    private fun loadCatalogs() {
        locales = parseLocales(GaussNative.listLocales())
        layouts = parseLayouts(GaussNative.listLayouts())
    }

    private fun parseLocales(raw: String?): List<LocaleEntry> {
        if (raw.isNullOrEmpty()) return emptyList()
        val arr = JSONArray(raw)
        return buildList(arr.length()) {
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                add(LocaleEntry(o.optString("id"), o.optString("name"), o.optBoolean("rtl"), o.optString("mode")))
            }
        }
    }

    private fun parseLayouts(raw: String?): List<LayoutEntry> {
        if (raw.isNullOrEmpty()) return emptyList()
        val arr = JSONArray(raw)
        return buildList(arr.length()) {
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                add(LayoutEntry(o.optString("id"), o.optString("name"), o.optString("category")))
            }
        }
    }

    private fun fetchKeyRows(): List<List<GaussKeyboardView.KeySpec>> {
        if (engineHandle == 0L) return emptyList()
        val shifted = shiftState != GaussKeyboardView.ShiftState.OFF
        val raw = GaussNative.keyRows(engineHandle, shifted) ?: return emptyList()
        val rows = JSONArray(raw)
        return buildList(rows.length()) {
            for (r in 0 until rows.length()) {
                val rowArr = rows.getJSONArray(r)
                add(
                    buildList(rowArr.length()) {
                        for (c in 0 until rowArr.length()) {
                            val obj = rowArr.getJSONObject(c)
                            add(
                                GaussKeyboardView.KeySpec(
                                    token = obj.optString("token"),
                                    label = obj.optString("label"),
                                    sub = obj.optString("sub", ""),
                                    weight = obj.optDouble("weight", 1.0).toFloat(),
                                    role = obj.optString("role", "char"),
                                ),
                            )
                        }
                    },
                )
            }
        }
    }

    private fun applyActiveLocaleAndLayout() {
        if (engineHandle == 0L) return
        GaussNative.setLocale(engineHandle, currentLocale)
        GaussNative.setLayout(engineHandle, currentLayout)
    }

    private fun switchLocale(newLocale: String) {
        if (newLocale == currentLocale) {
            drawerMode = DrawerMode.NONE
            rebuildAll()
            return
        }
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        previousLocale = currentLocale
        currentLocale = newLocale
        shiftState = GaussKeyboardView.ShiftState.OFF
        symbolLayer = GaussKeyboardView.SymbolLayer.ALPHA
        drawerMode = DrawerMode.NONE
        activeSuggestions = emptyList()
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    private fun switchLayout(newLayout: String) {
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        currentLayout = newLayout
        shiftState = GaussKeyboardView.ShiftState.OFF
        symbolLayer = GaussKeyboardView.SymbolLayer.ALPHA
        drawerMode = DrawerMode.NONE
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    private fun cyclePosture() {
        val tier = currentSizeTier()
        posture = when (tier) {
            GaussKeyboardView.SizeTier.TABLET -> when (posture) {
                LayoutPosture.DOCKED -> LayoutPosture.SPLIT
                LayoutPosture.SPLIT -> LayoutPosture.ONE_HAND_LEFT
                LayoutPosture.ONE_HAND_LEFT -> LayoutPosture.ONE_HAND_RIGHT
                LayoutPosture.ONE_HAND_RIGHT -> LayoutPosture.DOCKED
            }
            else -> when (posture) {
                LayoutPosture.DOCKED -> LayoutPosture.ONE_HAND_LEFT
                LayoutPosture.ONE_HAND_LEFT -> LayoutPosture.ONE_HAND_RIGHT
                else -> LayoutPosture.DOCKED
            }
        }
        rebuildAll()
    }

    // --- UI Rendering ---

    private fun roundedPill(bgColor: Int, radiusDp: Float = 6f): GradientDrawable =
        GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(radiusDp)
            setColor(bgColor)
        }

    private fun rebuildAll() {
        val dark = isDarkTheme()
        val barBg = Color.parseColor(if (dark) "#1C1C1E" else "#D1D5DB")
        rootLayout?.setBackgroundColor(barBg)
        rebuildAccessoryBar()
        rebuildCodingStrip()
        rebuildDrawer()
        refreshKeyboardSurface()
    }

    private fun rebuildAccessoryBar() {
        val bar = accessoryBar ?: return
        bar.layoutParams = LinearLayout.LayoutParams(ergonomicBarWidthPx(), LinearLayout.LayoutParams.WRAP_CONTENT)
        bar.removeAllViews()
        val dark = isDarkTheme()
        val ink = Color.parseColor(if (dark) "#F9FAFB" else "#111827")
        val muted = Color.parseColor(if (dark) "#9CA3AF" else "#4B5563")
        val divColor = Color.parseColor(if (dark) "#38383A" else "#B0B5BD")

        val centerStrip = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }
        val pillBg = Color.parseColor(if (dark) "#2C2C2E" else "#ADB3BC")
        val accentBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")
        val stopBg = Color.parseColor(if (dark) "#B91C1C" else "#DC2626")

        if (voiceStage != GaussVoiceController.Stage.IDLE) {
            val meter = RMS_BARS[voiceRmsLevel.coerceIn(0, RMS_BARS.lastIndex)]
            val stageLabel = if (voiceStage == GaussVoiceController.Stage.RECORDING) {
                "🎙 녹음 중 $meter"
            } else {
                "🎙 인식 중…"
            }
            centerStrip.addView(
                TextView(this).apply {
                    text = stageLabel
                    setTextColor(accentBg)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dp(4), 0, dp(6), 0)
                },
            )
            val regId = voiceSnapshotRegister ?: activeVoiceRegister()
            centerStrip.addView(
                makeDrawerItem("말투: ${registerLabel(regId)}", pillBg, ink, 11.5f) {
                    cycleVoiceRegister()
                },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, dp(30)).apply {
                    setMargins(dp(4), 0, dp(4), 0)
                },
            )
            centerStrip.addView(
                makeDrawerItem("중지", stopBg, Color.WHITE, 11.5f) {
                    stopVoiceDictation()
                },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, dp(30)).apply {
                    setMargins(dp(2), 0, dp(4), 0)
                },
            )
        } else if (lastVoiceRawText != null && !isSensitiveField) {
            centerStrip.addView(
                TextView(this).apply {
                    text = statusOverride.ifEmpty { "음성 정리 완료" }
                    setTextColor(muted)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dp(4), 0, dp(6), 0)
                },
            )
            centerStrip.addView(
                makeDrawerItem("원문복원", accentBg, Color.WHITE, 11.5f) {
                    revertLastVoiceToRaw()
                },
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, dp(30)).apply {
                    setMargins(dp(4), 0, dp(4), 0)
                },
            )
        } else if (statusOverride.isNotEmpty()) {
            centerStrip.addView(
                TextView(this).apply {
                    text = statusOverride
                    setTextColor(Color.parseColor(if (dark) "#4DA3FF" else "#007AFF"))
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    gravity = Gravity.CENTER
                },
            )
        } else if (activeSuggestions.isNotEmpty() && !isSensitiveField) {
            val top3 = activeSuggestions.take(3)
            top3.forEachIndexed { idx, cand ->
                if (idx > 0) {
                    centerStrip.addView(
                        View(this).apply { setBackgroundColor(divColor) },
                        LinearLayout.LayoutParams(dp(1), dp(18)).apply { setMargins(dp(4), 0, dp(4), 0) },
                    )
                }
                val btn = TextView(this).apply {
                    text = cand
                    setTextColor(ink)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                    gravity = Gravity.CENTER
                    setPadding(dp(8), dp(4), dp(8), dp(4))
                    setOnClickListener {
                        if (engineHandle != 0L) applyEvent(GaussNative.pickCandidate(engineHandle, idx))
                    }
                }
                centerStrip.addView(btn, LinearLayout.LayoutParams(0, dp(34), 1f))
            }
        } else {
            val locName = locales.firstOrNull { it.id == currentLocale }?.name ?: currentLocale
            val layName = layouts.firstOrNull { it.id == currentLayout }?.name ?: currentLayout
            val info = if (currentLocale == "ko") "$locName · $layName" else locName
            val suffix = when {
                isLockedDevice -> " · Locked · Basic Input"
                isSensitiveField -> " · Private"
                isCodingApp -> " · Code"
                else -> ""
            }
            centerStrip.addView(
                TextView(this).apply {
                    text = "$info$suffix"
                    setTextColor(muted)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                    gravity = Gravity.CENTER
                },
            )
        }
        bar.addView(centerStrip, LinearLayout.LayoutParams(0, dp(36), 1f))

        val iconBg = Color.parseColor(if (dark) "#2C2C2E" else "#ADB3BC")
        val activeBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")

        // Master voice gate (REQ-VOICE-4, REQ-AI-3): hidden when voice off or sensitive field
        if (prefs.voiceEnabled && !isSensitiveField) {
            val micActive = voiceStage != GaussVoiceController.Stage.IDLE
            bar.addView(
                makeIconChip("🎙", if (micActive) activeBg else iconBg, if (micActive) Color.WHITE else ink) {
                    toggleVoiceDictation()
                },
            )
        }
        bar.addView(
            makeIconChip("☺", if (drawerMode == DrawerMode.TOOLS) activeBg else iconBg, if (drawerMode == DrawerMode.TOOLS) Color.WHITE else ink) {
                drawerMode = if (drawerMode == DrawerMode.TOOLS) DrawerMode.NONE else DrawerMode.TOOLS
                rebuildAll()
            },
        )
        bar.addView(
            makeIconChip("🌐", if (drawerMode == DrawerMode.LOCALES) activeBg else iconBg, if (drawerMode == DrawerMode.LOCALES) Color.WHITE else ink) {
                drawerMode = if (drawerMode == DrawerMode.LOCALES) DrawerMode.NONE else DrawerMode.LOCALES
                rebuildAll()
            },
        )
        bar.addView(
            makeIconChip("⌨", if (drawerMode == DrawerMode.LAYOUTS) activeBg else iconBg, if (drawerMode == DrawerMode.LAYOUTS) Color.WHITE else ink) {
                drawerMode = if (drawerMode == DrawerMode.LAYOUTS) DrawerMode.NONE else DrawerMode.LAYOUTS
                rebuildAll()
            },
        )
        bar.addView(
            makeIconChip("⊟", if (posture != LayoutPosture.DOCKED) activeBg else iconBg, if (posture != LayoutPosture.DOCKED) Color.WHITE else ink) {
                cyclePosture()
            },
        )
    }

    private fun rebuildCodingStrip() {
        val strip = codingStrip ?: return
        val wrap = codingWrapper ?: return
        strip.removeAllViews()
        val showCoding = (currentSizeTier() == GaussKeyboardView.SizeTier.TABLET && prefs.codingRowEnabled) || isCodingApp
        if (!showCoding || drawerMode != DrawerMode.NONE) {
            wrap.visibility = View.GONE
            return
        }
        wrap.visibility = View.VISIBLE
        strip.layoutParams = LinearLayout.LayoutParams(ergonomicBarWidthPx(), LinearLayout.LayoutParams.WRAP_CONTENT)

        val dark = isDarkTheme()
        val pillBg = Color.parseColor(if (dark) "#2C2C2E" else "#ADB3BC")
        val activeBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")
        val ink = Color.parseColor(if (dark) "#F9FAFB" else "#111827")

        val fnKeys = listOf(
            "Esc" to { sendMetaKey(KeyEvent.KEYCODE_ESCAPE) },
            "Tab" to { sendMetaKey(KeyEvent.KEYCODE_TAB) },
            "Ctrl" to {
                ctrlActive = !ctrlActive
                rebuildCodingStrip()
            },
            "Alt" to {
                altActive = !altActive
                rebuildCodingStrip()
            },
            "←" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_LEFT) },
            "↓" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_DOWN) },
            "↑" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_UP) },
            "→" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_RIGHT) },
        )
        for ((label, action) in fnKeys) {
            val active = (label == "Ctrl" && ctrlActive) || (label == "Alt" && altActive)
            val btn = Button(this).apply {
                text = label
                isAllCaps = false
                setTextColor(if (active) Color.WHITE else ink)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                background = roundedPill(if (active) activeBg else pillBg, 6f)
                setPadding(dp(2), dp(2), dp(2), dp(2))
                minimumWidth = 0
                minimumHeight = 0
                stateListAnimator = null
                setOnClickListener { action() }
            }
            strip.addView(btn, LinearLayout.LayoutParams(0, dp(34), 1f).apply { setMargins(dp(3), 0, dp(3), 0) })
        }
    }

    private fun rebuildDrawer() {
        val drawer = drawerContainer ?: return
        drawer.removeAllViews()
        if (drawerMode == DrawerMode.NONE) {
            drawer.visibility = View.GONE
            keyboardView?.visibility = View.VISIBLE
            return
        }
        drawer.visibility = View.VISIBLE
        keyboardView?.visibility = View.GONE

        val dark = isDarkTheme()
        val itemBg = Color.parseColor(if (dark) "#2C2C2E" else "#FFFFFF")
        val activeBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")
        val ink = Color.parseColor(if (dark) "#F9FAFB" else "#111827")
        val muted = Color.parseColor(if (dark) "#9CA3AF" else "#4B5563")

        val container = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(ergonomicBarWidthPx(), dp(245)).apply {
                gravity = Gravity.CENTER_HORIZONTAL
            }
        }

        if (drawerMode == DrawerMode.TOOLS) {
            val tabs = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                setPadding(dp(4), dp(2), dp(4), dp(6))
            }
            val tabDefs = listOf(
                ToolsTab.EMOJI to "이모지",
                ToolsTab.SNIPPETS to "상용구",
                ToolsTab.CLIPBOARD to "클립보드",
            )
            for ((tab, title) in tabDefs) {
                val sel = toolsTab == tab
                tabs.addView(
                    makeDrawerItem(title, if (sel) activeBg else itemBg, if (sel) Color.WHITE else ink) {
                        toolsTab = tab
                        rebuildDrawer()
                    },
                    LinearLayout.LayoutParams(0, dp(34), 1f).apply { setMargins(dp(3), 0, dp(3), 0) },
                )
            }
            container.addView(tabs)
        }

        val scroll = ScrollView(this).apply {
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f)
        }
        val grid = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val cols = when (currentSizeTier()) {
            GaussKeyboardView.SizeTier.TABLET -> 4
            GaussKeyboardView.SizeTier.MEDIUM -> 3
            GaussKeyboardView.SizeTier.PHONE -> 2
        }

        when (drawerMode) {
            DrawerMode.LOCALES -> {
                locales.chunked(cols).forEach { chunk ->
                    val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                    for (loc in chunk) {
                        val active = loc.id == currentLocale
                        val rtlTag = if (loc.rtl) " · RTL" else ""
                        row.addView(
                            makeDrawerItem("${loc.name} (${loc.id})$rtlTag", if (active) activeBg else itemBg, if (active) Color.WHITE else ink) {
                                switchLocale(loc.id)
                            },
                            LinearLayout.LayoutParams(0, dp(42), 1f).apply { setMargins(dp(4), dp(4), dp(4), dp(4)) },
                        )
                    }
                    grid.addView(row)
                }
            }
            DrawerMode.LAYOUTS -> {
                layouts.chunked(cols).forEach { chunk ->
                    val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                    for (lay in chunk) {
                        val active = lay.id == currentLayout
                        row.addView(
                            makeDrawerItem(lay.name, if (active) activeBg else itemBg, if (active) Color.WHITE else ink) {
                                switchLayout(lay.id)
                            },
                            LinearLayout.LayoutParams(0, dp(42), 1f).apply { setMargins(dp(4), dp(4), dp(4), dp(4)) },
                        )
                    }
                    grid.addView(row)
                }
            }
            DrawerMode.TOOLS -> when (toolsTab) {
                ToolsTab.EMOJI -> {
                    val emojiCols = if (currentSizeTier() == GaussKeyboardView.SizeTier.PHONE) 6 else 8
                    COMMON_EMOJI.chunked(emojiCols).forEach { chunk ->
                        val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                        for (em in chunk) {
                            row.addView(
                                makeDrawerItem(em, itemBg, ink, textSp = 20f) { onLiteralText(em) },
                                LinearLayout.LayoutParams(0, dp(44), 1f).apply { setMargins(dp(3), dp(3), dp(3), dp(3)) },
                            )
                        }
                        grid.addView(row)
                    }
                }
                ToolsTab.SNIPPETS -> {
                    for (sn in prefs.snippets) {
                        grid.addView(
                            makeDrawerItem(sn, itemBg, ink) {
                                onLiteralText(sn)
                                drawerMode = DrawerMode.NONE
                                rebuildAll()
                            },
                            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(42)).apply {
                                setMargins(dp(4), dp(3), dp(4), dp(3))
                            },
                        )
                    }
                }
                ToolsTab.CLIPBOARD -> {
                    if (isSensitiveField) {
                        grid.addView(infoNotice("보안 입력란에서는 클립보드가 차단됩니다.", muted))
                    } else if (!prefs.clipboardHistoryEnabled) {
                        grid.addView(infoNotice("클립보드 기록이 꺼져 있습니다. Gauss 설정에서 켤 수 있습니다.", muted))
                    } else if (clipHistory.isEmpty()) {
                        grid.addView(infoNotice("복사된 항목이 없습니다.", muted))
                    } else {
                        grid.addView(
                            makeDrawerItem("클립보드 전체 삭제", Color.parseColor(if (dark) "#3A2525" else "#FEE2E2"), Color.parseColor(if (dark) "#FCA5A5" else "#B91C1C")) {
                                clipHistory.clear()
                                rebuildDrawer()
                            },
                            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(36)).apply {
                                setMargins(dp(4), dp(2), dp(4), dp(6))
                            },
                        )
                        val sorted = clipHistory.sortedByDescending { it.pinned }
                        for (item in sorted) {
                            val row = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
                            val preview = if (item.text.length > 42) "${item.text.take(42)}…" else item.text
                            row.addView(
                                makeDrawerItem(preview, itemBg, ink) {
                                    onLiteralText(item.text)
                                    drawerMode = DrawerMode.NONE
                                    rebuildAll()
                                },
                                LinearLayout.LayoutParams(0, dp(42), 1f).apply { setMargins(dp(4), dp(3), dp(3), dp(3)) },
                            )
                            row.addView(
                                makeDrawerItem(if (item.pinned) "📌" else "○", if (item.pinned) activeBg else itemBg, if (item.pinned) Color.WHITE else ink) {
                                    item.pinned = !item.pinned
                                    rebuildDrawer()
                                },
                                LinearLayout.LayoutParams(dp(42), dp(42)).apply { setMargins(0, dp(3), dp(4), dp(3)) },
                            )
                            grid.addView(row)
                        }
                    }
                }
            }
            DrawerMode.NONE -> Unit
        }
        scroll.addView(grid)
        container.addView(scroll)
        drawer.addView(container)
    }

    private fun infoNotice(msg: String, color: Int): TextView = TextView(this).apply {
        text = msg
        setTextColor(color)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
        gravity = Gravity.CENTER
        setPadding(dp(16), dp(32), dp(16), dp(32))
    }

    private fun refreshKeyboardSurface() {
        val kbd = keyboardView ?: return
        val tier = currentSizeTier()
        val oneHand = when (posture) {
            LayoutPosture.ONE_HAND_LEFT -> -1
            LayoutPosture.ONE_HAND_RIGHT -> 1
            else -> 0
        }
        kbd.configure(
            keyRows = fetchKeyRows(),
            layoutId = currentLayout,
            shift = shiftState,
            symbols = symbolLayer,
            numberRow = tier != GaussKeyboardView.SizeTier.PHONE,
            split = tier == GaussKeyboardView.SizeTier.TABLET && posture == LayoutPosture.SPLIT,
            oneHand = oneHand,
            tier = tier,
            haptics = prefs.hapticsEnabled,
            flickSubs = prefs.flickSubLabels,
            swipe = prefs.swipeEnabled && !isSensitiveField && !isCodingApp,
            heightScale = prefs.heightMultiplier(),
        )
    }

    private fun sendMetaKey(keyCode: Int) {
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        val ic = currentInputConnection ?: return
        var meta = 0
        if (ctrlActive) meta = meta or KeyEvent.META_CTRL_ON
        if (altActive) meta = meta or KeyEvent.META_ALT_ON
        ic.sendKeyEvent(KeyEvent(0, 0, KeyEvent.ACTION_DOWN, keyCode, 0, meta))
        ic.sendKeyEvent(KeyEvent(0, 0, KeyEvent.ACTION_UP, keyCode, 0, meta))
        if (ctrlActive || altActive) {
            ctrlActive = false
            altActive = false
            rebuildCodingStrip()
        }
    }

    private fun applyEvent(json: String?) {
        val ic = currentInputConnection ?: return
        if (json.isNullOrEmpty()) return
        val obj = JSONObject(json)
        val commit = obj.optString("commit", "")
        val preedit = obj.optString("preedit", "")
        val backspace = obj.optBoolean("backspace", false)
        val deleteCount = obj.optInt("delete_count", 0)
        val suggArray = obj.optJSONArray("suggestions")

        activeSuggestions = buildList {
            if (suggArray != null && !isSensitiveField) {
                for (i in 0 until minOf(suggArray.length(), 3)) {
                    val item = suggArray.optString(i, "")
                    if (item.isNotEmpty()) add(item)
                }
            }
        }

        if (deleteCount > 0) {
            runCatching { ic.deleteSurroundingText(deleteCount, 0) }
        }
        if (backspace) {
            val ok = runCatching { ic.deleteSurroundingText(1, 0) }.getOrDefault(false)
            if (!ok) {
                runCatching {
                    ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DEL))
                    ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_DEL))
                }
            }
        }
        if (commit.isNotEmpty()) {
            clearVoiceRevertState()
            runCatching { ic.commitText(commit, 1) }
        }
        if (preedit.isNotEmpty()) {
            val composed = runCatching { ic.setComposingText(preedit, 1) }.getOrDefault(false)
            if (!composed) {
                runCatching { ic.commitText(preedit, 1) }
            }
        } else if (commit.isNotEmpty() || backspace || deleteCount > 0) {
            runCatching { ic.finishComposingText() }
        }
        rebuildAccessoryBar()
    }

    // --- Voice Dictation & Gauss Register UX ---

    private fun activeVoiceRegister(): String = voiceRegisterOverride ?: prefs.voiceRegister

    private fun clearVoiceRevertState() {
        lastVoiceStyledText = null
        lastVoiceRawText = null
    }

    private fun toggleVoiceDictation() {
        if (!prefs.voiceEnabled || isSensitiveField) return
        if (voiceController.isActive()) {
            stopVoiceDictation()
        } else {
            clearVoiceRevertState()
            voiceRegisterOverride = null
            voiceSnapshotRegister = null
            statusOverride = ""
            voiceController.start(
                GaussVoiceController.VoiceSessionConfig(
                    localeTag = bcp47Tag(currentLocale),
                    asrUrl = prefs.asrEndpointUrl,
                    asrModel = prefs.asrModel,
                    apiKey = prefs.voiceApiKey,
                ),
            )
        }
    }

    private fun stopVoiceDictation() {
        if (voiceSnapshotRegister == null) {
            voiceSnapshotRegister = activeVoiceRegister()
        }
        voiceController.stop()
    }

    private fun cycleVoiceRegister() {
        if (voiceStage == GaussVoiceController.Stage.RECOGNIZING) return
        val cur = activeVoiceRegister()
        val idx = VOICE_REGISTER_ORDER.indexOf(cur).let { if (it < 0) 0 else it }
        val next = VOICE_REGISTER_ORDER[(idx + 1) % VOICE_REGISTER_ORDER.size]
        voiceRegisterOverride = next
        statusOverride = "말투: ${registerLabel(next)}"
        rebuildAccessoryBar()
    }

    private fun revertLastVoiceToRaw() {
        if (isSensitiveField) {
            clearVoiceRevertState()
            rebuildAccessoryBar()
            return
        }
        val raw = lastVoiceRawText ?: return
        val styled = lastVoiceStyledText
        val ic = currentInputConnection ?: return
        if (!styled.isNullOrEmpty()) {
            val before = ic.getTextBeforeCursor(styled.length, 0)?.toString()
            if (before == styled) {
                ic.deleteSurroundingText(styled.length, 0)
            }
        }
        ic.commitText(raw, 1)
        clearVoiceRevertState()
        statusOverride = "원문으로 복원됨"
        rebuildAccessoryBar()
    }

    override fun onStageChanged(stage: GaussVoiceController.Stage, statusText: String) {
        voiceStage = stage
        if (stage == GaussVoiceController.Stage.IDLE) {
            voiceRmsLevel = 0
        }
        if (statusText.isNotEmpty()) statusOverride = statusText
        rebuildAccessoryBar()
    }

    override fun onRmsLevel(level: Int) {
        if (voiceStage != GaussVoiceController.Stage.RECORDING) return
        if (voiceRmsLevel != level) {
            voiceRmsLevel = level
            rebuildAccessoryBar()
        }
    }

    override fun onTranscriptReady(rawText: String) {
        val reg = voiceSnapshotRegister ?: activeVoiceRegister()
        voiceSnapshotRegister = null
        voiceRegisterOverride = null
        if (isSensitiveField || !prefs.voiceEnabled || engineHandle == 0L) {
            clearVoiceRevertState()
            rebuildAccessoryBar()
            return
        }
        val resJson = GaussNative.voiceCleanup(
            engineHandle,
            rawText,
            reg,
            "inline",
            prefs.voiceFillerCleanup,
        )
        val obj = resJson?.let { runCatching { JSONObject(it) }.getOrNull() }
        if (obj != null && !obj.optBoolean("allowed", false)) {
            statusOverride = obj.optString("feedback", "민감한 입력란에서는 음성 정리가 차단됩니다")
            clearVoiceRevertState()
            rebuildAccessoryBar()
            return
        }
        val cleaned = obj?.optString("text", "")?.ifEmpty { rawText } ?: rawText
        val prompt = obj?.optString("prompt", "").orEmpty()
        val feedback = obj?.optString("feedback", "")?.ifEmpty { "음성 입력 완료" } ?: "음성 입력 완료"

        val llmUrl = prefs.llmEndpointUrl
        if (llmUrl.isNotBlank() && GaussPrefs.isSafeVoiceEndpoint(llmUrl) && reg != "raw" && prompt.isNotBlank()) {
            statusOverride = "말투 정리 중…"
            rebuildAccessoryBar()
            voiceController.rewriteWithLlm(
                llmUrl = llmUrl,
                llmModel = prefs.llmModel,
                apiKey = prefs.voiceApiKey,
                systemPrompt = prompt,
                userText = cleaned,
            ) { rewritten ->
                if (isSensitiveField || !prefs.voiceEnabled) {
                    clearVoiceRevertState()
                    rebuildAccessoryBar()
                    return@rewriteWithLlm
                }
                val finalText = rewritten?.ifBlank { null } ?: cleaned
                val finalFeedback = if (rewritten != null) {
                    "${registerLabel(reg)} 말투 적용됨"
                } else {
                    "오프라인 정리 적용됨"
                }
                commitVoiceTranscript(finalText, rawText, finalFeedback)
            }
            return
        }

        commitVoiceTranscript(cleaned, rawText, feedback)
    }

    private fun commitVoiceTranscript(finalText: String, rawText: String, feedback: String) {
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        currentInputConnection?.commitText(finalText, 1)
        if (finalText != rawText) {
            lastVoiceStyledText = finalText
            lastVoiceRawText = rawText
        } else {
            clearVoiceRevertState()
        }
        statusOverride = feedback
        rebuildAccessoryBar()
    }

    override fun onVoiceError(message: String) {
        voiceSnapshotRegister = null
        voiceRegisterOverride = null
        statusOverride = message
        rebuildAccessoryBar()
    }

    private fun registerLabel(id: String): String = when (id) {
        "polite" -> "해요"
        "formal" -> "합쇼"
        "brief" -> "보고"
        "casual" -> "반말"
        else -> "원문"
    }

    private fun bcp47Tag(localeId: String): String = when (localeId) {
        "ko" -> "ko-KR"
        "ja" -> "ja-JP"
        "pinyin", "zh" -> "zh-CN"
        "chewing" -> "zh-TW"
        "en" -> "en-US"
        else -> localeId
    }

    private fun makeIconChip(label: String, bg: Int, fg: Int, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fg)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            background = roundedPill(bg, 6f)
            setPadding(dp(6), dp(2), dp(6), dp(2))
            minimumWidth = 0
            minimumHeight = 0
            stateListAnimator = null
            layoutParams = LinearLayout.LayoutParams(dp(40), dp(34)).apply { setMargins(dp(4), 0, 0, 0) }
            setOnClickListener { onClick() }
        }

    private fun makeDrawerItem(label: String, bg: Int, fg: Int, textSp: Float = 12f, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fg)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, textSp)
            background = roundedPill(bg, 6f)
            setPadding(dp(6), dp(2), dp(6), dp(2))
            minimumWidth = 0
            minimumHeight = 0
            stateListAnimator = null
            setOnClickListener { onClick() }
        }

    private fun dp(v: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()

    private fun dp(v: Float): Float =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, resources.displayMetrics)

    companion object {
        private val VOICE_REGISTER_ORDER = listOf("raw", "polite", "formal", "brief", "casual")
        private val RMS_BARS = listOf("▁", "▁▂", "▁▃▅", "▁▃▅▇", "▂▄▆█")
        private val CODING_PACKAGES = listOf("termux", "spck", "acode", "vim", "vscode", "github", "gitlab")
        private val MAIL_PACKAGES = listOf("gmail", "mail", "outlook", "k9", "thunderbird")
        private val CHAT_PACKAGES = listOf("kakao", "telegram", "whatsapp", "slack", "discord", "signal", "messenger")
        private val COMMON_EMOJI = listOf(
            "😀", "😂", "🥰", "😎", "🤔", "🙏", "👍", "🔥",
            "❤️", "✨", "🎉", "👏", "🙌", "😊", "😢", "😅",
            "🚀", "💻", "⌨️", "📱", "✅", "⚡", "🎯", "📌",
        )
    }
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
    external fun setDataDir(handle: Long, dir: String): Boolean
    external fun resetCalibration(handle: Long)
    external fun tap(handle: Long, x: Float, y: Float, width: Float, height: Float): String?
    external fun key(handle: Long, key: String): String?
    external fun swipe(handle: Long, path: String): String?
    external fun pickCandidate(handle: Long, index: Int): String?
    external fun openmoaDrag(handle: Long, consonant: String, dirs: String): String?
    external fun backspace(handle: Long): String?
    external fun commit(handle: Long): String?
    external fun reset(handle: Long)
    external fun listLocales(): String?
    external fun listLayouts(): String?
    external fun keyRows(handle: Long, shifted: Boolean): String?
    external fun voiceCleanup(
        handle: Long,
        text: String,
        register: String,
        format: String,
        fillerCleanup: Boolean,
    ): String?
}
