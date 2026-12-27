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
 * (43 locales, 28 layouts, dynamic keycap rows, 3-tier phone/landscape/tablet form factors).
 * Zero C++ runtime required.
 */
class GaussInputMethodService : InputMethodService() {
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

    private data class KeyCap(
        val token: String,
        val label: String,
    )

    private enum class FormFactor {
        PHONE,    // < 600dp
        MEDIUM,   // 600..839dp (landscape phone / foldable)
        TABLET,   // >= 840dp (tablet / Waydroid)
    }

    private enum class LayoutPosture {
        DOCKED,
        SPLIT,
        ONE_HAND_LEFT,
        ONE_HAND_RIGHT,
    }

    private enum class DrawerMode {
        NONE,
        LOCALES,
        LAYOUTS,
    }

    private var engineHandle: Long = 0L
    private var locales: List<LocaleEntry> = emptyList()
    private var layouts: List<LayoutEntry> = emptyList()

    private var currentLocale: String = "ko"
    private var previousLocale: String = "en"
    private var currentLayout: String = "dubeolsik"
    private var shiftActive: Boolean = false
    private var ctrlActive: Boolean = false
    private var altActive: Boolean = false
    private var isSensitiveField: Boolean = false
    private var posture: LayoutPosture = LayoutPosture.DOCKED
    private var drawerMode: DrawerMode = DrawerMode.NONE

    private var rootLayout: LinearLayout? = null
    private var topBar: LinearLayout? = null
    private var suggestionBar: LinearLayout? = null
    private var drawerContainer: LinearLayout? = null
    private var keysContainer: LinearLayout? = null
    private var modeStatusLabel: TextView? = null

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

    override fun onCreateInputView(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#181A1F"))
            setPadding(dp(4), dp(6), dp(4), dp(8))
        }

        val top = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val sugg = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(4), dp(3), dp(4), dp(3))
        }
        val status = TextView(this).apply {
            setTextColor(Color.parseColor("#AAB2C0"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        }
        sugg.addView(status)

        val drawer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        val keysBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        root.addView(top)
        root.addView(sugg)
        root.addView(drawer)
        root.addView(keysBox)

        rootLayout = root
        topBar = top
        suggestionBar = sugg
        drawerContainer = drawer
        keysContainer = keysBox
        modeStatusLabel = status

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
        applyActiveLocaleAndLayout()
        updateSuggestions(emptyList(), "")
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        if (engineHandle != 0L) {
            GaussNative.reset(engineHandle)
        }
        shiftActive = false
        ctrlActive = false
        altActive = false
        drawerMode = DrawerMode.NONE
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
                add(
                    LocaleEntry(
                        id = o.optString("id"),
                        name = o.optString("name"),
                        rtl = o.optBoolean("rtl", false),
                        mode = o.optString("mode", "direct"),
                    ),
                )
            }
        }
    }

    private fun parseLayouts(raw: String?): List<LayoutEntry> {
        if (raw.isNullOrEmpty()) return emptyList()
        val arr = JSONArray(raw)
        return buildList(arr.length()) {
            for (i in 0 until arr.length()) {
                val o = arr.getJSONObject(i)
                add(
                    LayoutEntry(
                        id = o.optString("id"),
                        name = o.optString("name"),
                        category = o.optString("category", "korean"),
                    ),
                )
            }
        }
    }

    private fun fetchKeyRows(): List<List<KeyCap>> {
        if (engineHandle == 0L) return emptyList()
        val raw = GaussNative.keyRows(engineHandle, shiftActive) ?: return emptyList()
        val rows = JSONArray(raw)
        return buildList(rows.length()) {
            for (r in 0 until rows.length()) {
                val rowArr = rows.getJSONArray(r)
                add(
                    buildList(rowArr.length()) {
                        for (c in 0 until rowArr.length()) {
                            val obj = rowArr.getJSONObject(c)
                            add(KeyCap(obj.optString("token"), obj.optString("label")))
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
        refreshStatusText("")
    }

    private fun switchLocale(newLocale: String) {
        if (newLocale == currentLocale) return
        onCommit()
        previousLocale = currentLocale
        currentLocale = newLocale
        shiftActive = false
        drawerMode = DrawerMode.NONE
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    private fun switchLayout(newLayout: String) {
        onCommit()
        currentLayout = newLayout
        shiftActive = false
        drawerMode = DrawerMode.NONE
        applyActiveLocaleAndLayout()
        rebuildAll()
    }

    private fun toggleLastTwoLocales() {
        val target = if (previousLocale != currentLocale) previousLocale else if (currentLocale == "ko") "en" else "ko"
        switchLocale(target)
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

    private fun postureLabel(): String = when (posture) {
        LayoutPosture.DOCKED -> "전체"
        LayoutPosture.SPLIT -> "분할"
        LayoutPosture.ONE_HAND_LEFT -> "왼손"
        LayoutPosture.ONE_HAND_RIGHT -> "오른손"
    }

    private fun rebuildAll() {
        rebuildTopBar()
        rebuildDrawer()
        rebuildKeyRows()
        refreshStatusText("")
    }

    private fun rebuildTopBar() {
        val bar = topBar ?: return
        bar.removeAllViews()

        val locName = locales.firstOrNull { it.id == currentLocale }?.name ?: currentLocale
        val layName = layouts.firstOrNull { it.id == currentLayout }?.name ?: currentLayout

        val langBtn = makeKeyButton(
            "언어 (${locales.size}): $locName",
            bg = if (drawerMode == DrawerMode.LOCALES) "#2D5BFF" else "#262A33",
            textSp = 12f,
        ) {
            drawerMode = if (drawerMode == DrawerMode.LOCALES) DrawerMode.NONE else DrawerMode.LOCALES
            rebuildAll()
        }
        val layoutBtn = makeKeyButton(
            "자판 (${layouts.size}): $layName",
            bg = if (drawerMode == DrawerMode.LAYOUTS) "#2D5BFF" else "#262A33",
            textSp = 12f,
        ) {
            drawerMode = if (drawerMode == DrawerMode.LAYOUTS) DrawerMode.NONE else DrawerMode.LAYOUTS
            rebuildAll()
        }
        val postureBtn = makeKeyButton(
            postureLabel(),
            bg = if (posture != LayoutPosture.DOCKED) "#27344D" else "#262A33",
            textSp = 12f,
        ) {
            cyclePosture()
        }

        bar.addView(langBtn, weightedParams(1.5f, dp(34)))
        bar.addView(layoutBtn, weightedParams(1.5f, dp(34)))
        bar.addView(postureBtn, weightedParams(0.7f, dp(34)))
    }

    private fun rebuildDrawer() {
        val drawer = drawerContainer ?: return
        drawer.removeAllViews()
        if (drawerMode == DrawerMode.NONE) {
            drawer.visibility = View.GONE
            return
        }
        drawer.visibility = View.VISIBLE

        val scroll = ScrollView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(170),
            )
        }
        val grid = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }
        val cols = when (currentFormFactor()) {
            FormFactor.TABLET -> 4
            FormFactor.MEDIUM -> 3
            FormFactor.PHONE -> 2
        }

        when (drawerMode) {
            DrawerMode.LOCALES -> {
                locales.chunked(cols).forEach { chunk ->
                    val row = newRow()
                    for (loc in chunk) {
                        val active = loc.id == currentLocale
                        val rtlTag = if (loc.rtl) " · RTL" else ""
                        row.addView(
                            makeKeyButton(
                                "${loc.name} (${loc.id})$rtlTag",
                                bg = if (active) "#2D5BFF" else "#252A34",
                                textSp = 12f,
                            ) { switchLocale(loc.id) },
                            weightedParams(1f, dp(38)),
                        )
                    }
                    grid.addView(row)
                }
            }
            DrawerMode.LAYOUTS -> {
                layouts.chunked(cols).forEach { chunk ->
                    val row = newRow()
                    for (lay in chunk) {
                        val active = lay.id == currentLayout
                        row.addView(
                            makeKeyButton(
                                lay.name,
                                bg = if (active) "#2D5BFF" else "#252A34",
                                textSp = 12f,
                            ) { switchLayout(lay.id) },
                            weightedParams(1f, dp(38)),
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

    private fun rebuildKeyRows() {
        val container = keysContainer ?: return
        container.removeAllViews()
        if (drawerMode != DrawerMode.NONE) return

        val ff = currentFormFactor()
        val keyHeight = when (ff) {
            FormFactor.TABLET -> dp(48)
            FormFactor.MEDIUM -> dp(44)
            FormFactor.PHONE -> dp(46)
        }
        val isSplit = ff == FormFactor.TABLET && posture == LayoutPosture.SPLIT

        // Apply one-hand side margin when in ONE_HAND_LEFT / ONE_HAND_RIGHT
        val widthPx = resources.displayMetrics.widthPixels
        val oneHandPad = (widthPx * 0.22f).toInt()
        when (posture) {
            LayoutPosture.ONE_HAND_LEFT -> container.setPadding(0, 0, oneHandPad, 0)
            LayoutPosture.ONE_HAND_RIGHT -> container.setPadding(oneHandPad, 0, 0, 0)
            else -> container.setPadding(0, 0, 0, 0)
        }

        // Tablet / Waydroid (>= 840dp): top coding function-key row
        if (ff == FormFactor.TABLET) {
            val fnRow = newRow()
            val fnKeys = listOf(
                "Esc" to { sendMetaKey(KeyEvent.KEYCODE_ESCAPE) },
                "Tab" to { sendMetaKey(KeyEvent.KEYCODE_TAB) },
                "Ctrl" to {
                    ctrlActive = !ctrlActive
                    rebuildKeyRows()
                },
                "Alt" to {
                    altActive = !altActive
                    rebuildKeyRows()
                },
                "←" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_LEFT) },
                "↓" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_DOWN) },
                "↑" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_UP) },
                "→" to { sendMetaKey(KeyEvent.KEYCODE_DPAD_RIGHT) },
            )
            fnKeys.forEachIndexed { idx, (label, action) ->
                if (isSplit && idx == 4) {
                    fnRow.addView(View(this), weightedParams(1.2f, dp(36)))
                }
                val bg = when {
                    label == "Ctrl" && ctrlActive -> "#2D5BFF"
                    label == "Alt" && altActive -> "#2D5BFF"
                    else -> "#232832"
                }
                fnRow.addView(
                    makeKeyButton(label, bg = bg, textSp = 12f) { action() },
                    weightedParams(1f, dp(36)),
                )
            }
            container.addView(fnRow)
        }

        // Medium / Tablet (>= 600dp): dedicated number row
        if (ff != FormFactor.PHONE) {
            val numRow = newRow()
            "1234567890".forEachIndexed { idx, d ->
                if (isSplit && idx == 5) {
                    numRow.addView(View(this), weightedParams(1.2f, dp(38)))
                }
                val s = d.toString()
                numRow.addView(
                    makeKeyButton(s, bg = "#252932", textSp = 13f) { onKey(s) },
                    weightedParams(1f, dp(38)),
                )
            }
            container.addView(numRow)
        }

        val rows = fetchKeyRows()
        val isCompactKeypad = rows.isNotEmpty() && rows.all { it.size <= 4 }

        rows.forEachIndexed { rowIdx, caps ->
            val line = newRow()
            val isLastAlphaRow = !isCompactKeypad && rowIdx == rows.lastIndex
            if (isLastAlphaRow) {
                val shiftBg = if (shiftActive) "#2D5BFF" else "#343946"
                line.addView(
                    makeKeyButton("⇧", bg = shiftBg) {
                        shiftActive = !shiftActive
                        rebuildKeyRows()
                    },
                    weightedParams(1.3f, keyHeight),
                )
            }
            val splitMid = (caps.size + 1) / 2
            caps.forEachIndexed { idx, cap ->
                if (isSplit && !isCompactKeypad && idx == splitMid) {
                    line.addView(View(this), weightedParams(1.4f, keyHeight))
                }
                line.addView(
                    makeKeyButton(cap.label) {
                        onKey(cap.token)
                        if (shiftActive) {
                            shiftActive = false
                            rebuildKeyRows()
                        }
                    },
                    weightedParams(1f, keyHeight),
                )
            }
            if (isLastAlphaRow) {
                line.addView(
                    makeKeyButton("⌫", bg = "#343946") { onBackspace() },
                    weightedParams(1.3f, keyHeight),
                )
            }
            container.addView(line)
        }

        val bottom = newRow()
        val globeBtn = makeKeyButton("🌐", bg = "#343946") {
            toggleLastTwoLocales()
        }.apply {
            setOnLongClickListener {
                drawerMode = DrawerMode.LOCALES
                rebuildAll()
                true
            }
        }
        bottom.addView(globeBtn, weightedParams(1.2f, keyHeight))
        if (isCompactKeypad) {
            bottom.addView(
                makeKeyButton("⌫", bg = "#343946") { onBackspace() },
                weightedParams(1.2f, keyHeight),
            )
        }
        if (isSplit) {
            bottom.addView(makeKeyButton("Space", bg = "#2B303B") { onKey(" ") }, weightedParams(2.2f, keyHeight))
            bottom.addView(View(this), weightedParams(1.2f, keyHeight))
            bottom.addView(makeKeyButton("Space", bg = "#2B303B") { onKey(" ") }, weightedParams(2.2f, keyHeight))
        } else {
            bottom.addView(makeKeyButton("Space", bg = "#2B303B") { onKey(" ") }, weightedParams(4.0f, keyHeight))
        }
        bottom.addView(
            makeKeyButton("↵", bg = "#2D5BFF") { sendEnter() },
            weightedParams(1.4f, keyHeight),
        )
        container.addView(bottom)
    }

    private fun sendMetaKey(keyCode: Int) {
        onCommit()
        val ic = currentInputConnection ?: return
        var meta = 0
        if (ctrlActive) meta = meta or KeyEvent.META_CTRL_ON
        if (altActive) meta = meta or KeyEvent.META_ALT_ON
        ic.sendKeyEvent(KeyEvent(0, 0, KeyEvent.ACTION_DOWN, keyCode, 0, meta))
        ic.sendKeyEvent(KeyEvent(0, 0, KeyEvent.ACTION_UP, keyCode, 0, meta))
        if (ctrlActive || altActive) {
            ctrlActive = false
            altActive = false
            rebuildKeyRows()
        }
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

    private fun refreshStatusText(preedit: String) {
        val locName = locales.firstOrNull { it.id == currentLocale }?.name ?: currentLocale
        val layName = layouts.firstOrNull { it.id == currentLayout }?.name ?: currentLayout
        val base = if (currentLocale == "ko") "$locName · $layName" else locName
        modeStatusLabel?.text = when {
            isSensitiveField -> "$base · Private"
            preedit.isNotEmpty() -> "$base · $preedit"
            else -> base
        }
    }

    private fun updateSuggestions(suggestions: List<String>, preedit: String) {
        val bar = suggestionBar ?: return
        bar.removeAllViews()
        if (suggestions.isEmpty()) {
            val status = modeStatusLabel ?: TextView(this)
            refreshStatusText(preedit)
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
    external fun listLocales(): String?
    external fun listLayouts(): String?
    external fun keyRows(handle: Long, shifted: Boolean): String?
}
