package com.gausskeyboard

import android.content.res.Configuration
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
import android.widget.ScrollView
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject

/**
 * Responsive Android InputMethodService backed by pure-Rust libgauss_mobile_ffi.so
 * and the iOS/iPadOS-grade GaussKeyboardView Canvas surface.
 * 43 locales, 28 layouts, swipe/glide, OpenMoa 8-way drag, spacebar trackpad, zero C++ runtime.
 */
class GaussInputMethodService : InputMethodService(), GaussKeyboardView.Listener {
    private data class LocaleEntry(
        val id: String,
        val name: String,
        val rtl: Boolean,
        val mode: String,
    )

    private data class LayoutEntry(
        val id: String,
        val name: String,
        val category: String,
    )

    private enum class FormFactor { PHONE, MEDIUM, TABLET }
    private enum class LayoutPosture { DOCKED, SPLIT, ONE_HAND_LEFT, ONE_HAND_RIGHT }
    private enum class DrawerMode { NONE, LOCALES, LAYOUTS }

    private var engineHandle: Long = 0L
    private var locales: List<LocaleEntry> = emptyList()
    private var layouts: List<LayoutEntry> = emptyList()

    private var currentLocale: String = "ko"
    private var previousLocale: String = "en"
    private var currentLayout: String = "dubeolsik"
    private var shiftState: GaussKeyboardView.ShiftState = GaussKeyboardView.ShiftState.OFF
    private var ctrlActive: Boolean = false
    private var altActive: Boolean = false
    private var isSensitiveField: Boolean = false
    private var posture: LayoutPosture = LayoutPosture.DOCKED
    private var drawerMode: DrawerMode = DrawerMode.NONE
    private var activeSuggestions: List<String> = emptyList()
    private var statusOverride: String = ""

    private var rootLayout: LinearLayout? = null
    private var accessoryBar: LinearLayout? = null
    private var codingStrip: LinearLayout? = null
    private var drawerContainer: LinearLayout? = null
    private var keyboardView: GaussKeyboardView? = null

    override fun onCreate() {
        super.onCreate()
        engineHandle = GaussNative.create()
        loadCatalogs()
        applyActiveLocaleAndLayout()
    }

    override fun onDestroy() {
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
        }

        val accBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(6), dp(4), dp(6), dp(4))
        }
        val coding = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(4), dp(2), dp(4), dp(2))
        }
        val drawer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        val kbd = GaussKeyboardView(this).apply {
            listener = this@GaussInputMethodService
        }

        root.addView(accBar)
        root.addView(coding)
        root.addView(drawer)
        root.addView(kbd)

        rootLayout = root
        accessoryBar = accBar
        codingStrip = coding
        drawerContainer = drawer
        keyboardView = kbd

        rebuildAll()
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
        activeSuggestions = emptyList()
        statusOverride = ""
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        if (engineHandle != 0L) {
            GaussNative.reset(engineHandle)
        }
        shiftState = GaussKeyboardView.ShiftState.OFF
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

    override fun onFlickText(text: String) {
        if (engineHandle == 0L) return
        applyEvent(GaussNative.commit(engineHandle))
        currentInputConnection?.commitText(text, 1)
    }

    override fun onSwipe(path: String) {
        if (engineHandle == 0L) return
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
        if (engineHandle != 0L) {
            applyEvent(GaussNative.commit(engineHandle))
        }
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
        if (deleteLen > 0) {
            ic.deleteSurroundingText(deleteLen, 0)
        }
    }

    override fun onDeletePreview(count: Int) {
        statusOverride = if (count > 0) "단어 ${count}개 삭제 (오른쪽으로 밀면 취소)" else ""
        rebuildAccessoryBar()
    }

    override fun onCursorMove(dxSteps: Int, selecting: Boolean) {
        val ic = currentInputConnection ?: return
        if (engineHandle != 0L) {
            applyEvent(GaussNative.commit(engineHandle))
        }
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

    override fun onGlobeTap() {
        val target = if (previousLocale != currentLocale) previousLocale else if (currentLocale == "ko") "en" else "ko"
        switchLocale(target)
    }

    override fun onGlobeLongPress() {
        drawerMode = DrawerMode.LOCALES
        rebuildAll()
    }

    override fun onEnter() {
        if (engineHandle != 0L) {
            applyEvent(GaussNative.commit(engineHandle))
        }
        val ic = currentInputConnection ?: return
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER))
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER))
    }

    // --- Catalog & Layout State ---

    private fun currentFormFactor(): FormFactor {
        val widthDp = resources.configuration.screenWidthDp
        return when {
            widthDp >= 840 -> FormFactor.TABLET
            widthDp >= 600 -> FormFactor.MEDIUM
            else -> FormFactor.PHONE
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
        drawerMode = DrawerMode.NONE
        activeSuggestions = emptyList()
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    private fun switchLayout(newLayout: String) {
        if (engineHandle != 0L) applyEvent(GaussNative.commit(engineHandle))
        currentLayout = newLayout
        shiftState = GaussKeyboardView.ShiftState.OFF
        drawerMode = DrawerMode.NONE
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    private fun cyclePosture() {
        val ff = currentFormFactor()
        posture = when (ff) {
            FormFactor.TABLET -> when (posture) {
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
        bar.removeAllViews()
        val dark = isDarkTheme()
        val ink = Color.parseColor(if (dark) "#F9FAFB" else "#111827")
        val muted = Color.parseColor(if (dark) "#9CA3AF" else "#4B5563")
        val divColor = Color.parseColor(if (dark) "#38383A" else "#B0B5BD")

        // Centered 3-slot suggestion bar (or crisp status label)
        val centerStrip = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }
        if (statusOverride.isNotEmpty()) {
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
                        LinearLayout.LayoutParams(dp(1), dp(18)).apply {
                            setMargins(dp(4), 0, dp(4), 0)
                        },
                    )
                }
                val btn = TextView(this).apply {
                    text = cand
                    setTextColor(ink)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                    gravity = Gravity.CENTER
                    setPadding(dp(8), dp(4), dp(8), dp(4))
                    setOnClickListener {
                        if (engineHandle != 0L) {
                            applyEvent(GaussNative.pickCandidate(engineHandle, idx))
                        }
                    }
                }
                centerStrip.addView(btn, LinearLayout.LayoutParams(0, dp(32), 1f))
            }
        } else {
            val locName = locales.firstOrNull { it.id == currentLocale }?.name ?: currentLocale
            val layName = layouts.firstOrNull { it.id == currentLayout }?.name ?: currentLayout
            val info = if (currentLocale == "ko") "$locName · $layName" else locName
            centerStrip.addView(
                TextView(this).apply {
                    text = if (isSensitiveField) "$info · Private" else info
                    setTextColor(muted)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                    gravity = Gravity.CENTER
                },
            )
        }
        bar.addView(centerStrip, LinearLayout.LayoutParams(0, dp(34), 1f))

        // Compact right-side icon buttons: 🌐 (43 locales), ⌨ (28 layouts), ⊟ (posture)
        val iconBg = Color.parseColor(if (dark) "#2C2C2E" else "#BFC4CC")
        val activeBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")

        bar.addView(
            makeIconChip("🌐", if (drawerMode == DrawerMode.LOCALES) activeBg else iconBg, ink) {
                drawerMode = if (drawerMode == DrawerMode.LOCALES) DrawerMode.NONE else DrawerMode.LOCALES
                rebuildAll()
            },
        )
        bar.addView(
            makeIconChip("⌨", if (drawerMode == DrawerMode.LAYOUTS) activeBg else iconBg, ink) {
                drawerMode = if (drawerMode == DrawerMode.LAYOUTS) DrawerMode.NONE else DrawerMode.LAYOUTS
                rebuildAll()
            },
        )
        bar.addView(
            makeIconChip("⊟", if (posture != LayoutPosture.DOCKED) activeBg else iconBg, ink) {
                cyclePosture()
            },
        )
    }

    private fun rebuildCodingStrip() {
        val strip = codingStrip ?: return
        strip.removeAllViews()
        if (currentFormFactor() != FormFactor.TABLET || drawerMode != DrawerMode.NONE) {
            strip.visibility = View.GONE
            return
        }
        strip.visibility = View.VISIBLE
        val dark = isDarkTheme()
        val pillBg = Color.parseColor(if (dark) "#2C2C2E" else "#BFC4CC")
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
                setBackgroundColor(if (active) activeBg else pillBg)
                setPadding(dp(2), dp(2), dp(2), dp(2))
                minimumWidth = 0
                minimumHeight = 0
                setOnClickListener { action() }
            }
            strip.addView(
                btn,
                LinearLayout.LayoutParams(0, dp(32), 1f).apply { setMargins(dp(3), 0, dp(3), 0) },
            )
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

        val scroll = ScrollView(this).apply {
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(220))
        }
        val grid = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val cols = when (currentFormFactor()) {
            FormFactor.TABLET -> 4
            FormFactor.MEDIUM -> 3
            FormFactor.PHONE -> 2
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
                            LinearLayout.LayoutParams(0, dp(40), 1f).apply { setMargins(dp(3), dp(3), dp(3), dp(3)) },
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
                            LinearLayout.LayoutParams(0, dp(40), 1f).apply { setMargins(dp(3), dp(3), dp(3), dp(3)) },
                        )
                    }
                    grid.addView(row)
                }
            }
            DrawerMode.NONE -> Unit
        }
        scroll.addView(grid)
        drawer.addView(scroll)
    }

    private fun refreshKeyboardSurface() {
        val kbd = keyboardView ?: return
        val ff = currentFormFactor()
        val oneHand = when (posture) {
            LayoutPosture.ONE_HAND_LEFT -> -1
            LayoutPosture.ONE_HAND_RIGHT -> 1
            else -> 0
        }
        kbd.configure(
            keyRows = fetchKeyRows(),
            layoutId = currentLayout,
            shift = shiftState,
            numberRow = ff != FormFactor.PHONE,
            split = ff == FormFactor.TABLET && posture == LayoutPosture.SPLIT,
            oneHand = oneHand,
            phone = ff == FormFactor.PHONE,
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
            ic.deleteSurroundingText(deleteCount, 0)
        }
        if (backspace) {
            ic.deleteSurroundingText(1, 0)
        }
        if (commit.isNotEmpty()) {
            ic.commitText(commit, 1)
        }
        if (preedit.isNotEmpty()) {
            ic.setComposingText(preedit, 1)
        } else if (commit.isNotEmpty() || backspace || deleteCount > 0) {
            ic.finishComposingText()
        }
        rebuildAccessoryBar()
    }

    private fun makeIconChip(label: String, bg: Int, fg: Int, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fg)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            setBackgroundColor(bg)
            setPadding(dp(6), dp(2), dp(6), dp(2))
            minimumWidth = 0
            minimumHeight = 0
            layoutParams = LinearLayout.LayoutParams(dp(38), dp(32)).apply {
                setMargins(dp(3), 0, 0, 0)
            }
            setOnClickListener { onClick() }
        }

    private fun makeDrawerItem(label: String, bg: Int, fg: Int, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(fg)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setBackgroundColor(bg)
            setPadding(dp(4), dp(2), dp(4), dp(2))
            minimumWidth = 0
            minimumHeight = 0
            setOnClickListener { onClick() }
        }

    private fun dp(v: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), resources.displayMetrics).toInt()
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
    external fun swipe(handle: Long, path: String): String?
    external fun pickCandidate(handle: Long, index: Int): String?
    external fun openmoaDrag(handle: Long, consonant: String, dirs: String): String?
    external fun backspace(handle: Long): String?
    external fun commit(handle: Long): String?
    external fun reset(handle: Long)
    external fun listLocales(): String?
    external fun listLayouts(): String?
    external fun keyRows(handle: Long, shifted: Boolean): String?
}
