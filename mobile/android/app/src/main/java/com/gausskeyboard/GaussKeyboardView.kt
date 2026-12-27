package com.gausskeyboard

import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.min

/**
 * Native-grade custom Canvas keyboard view with true iOS/iPadOS proportions:
 * - Automatic Light/Dark system theme, 6dp rounded keycaps, 1.5dp bottom bevel shadow
 * - Ergonomic centered max-width (980dp) on wide tablets/Waydroid + dedicated Split thumb islands
 * - Working ?123 and #+= symbol layers, dual tablet Shift keys, comma/period/dismiss keys
 * - 4-slot multi-touch rollover, glowing swipe trail, OpenMoa 8-way drag, spacebar trackpad +
 *   2nd-finger selection, backspace drag-delete preview, and key flick-up
 */
class GaussKeyboardView(context: Context) : View(context) {
    data class KeySpec(
        val token: String,
        val label: String,
        val sub: String = "",
        val weight: Float = 1f,
        val role: String = "char",
    )

    enum class ShiftState { OFF, ONCE, CAPS_LOCK }
    enum class SymbolLayer { ALPHA, NUM_SYM, MORE_SYM }
    enum class SizeTier { PHONE, MEDIUM, TABLET }

    interface Listener {
        fun onKeyToken(token: String)
        fun onLiteralText(text: String)
        fun onSwipe(path: String)
        fun onOpenMoaDrag(consonant: String, dirs: String)
        fun onBackspace()
        fun onDeleteWords(count: Int)
        fun onDeletePreview(count: Int)
        fun onCursorMove(dxSteps: Int, selecting: Boolean)
        fun onShiftChanged(state: ShiftState)
        fun onSymbolLayerChanged(layer: SymbolLayer)
        fun onGlobeTap()
        fun onGlobeLongPress()
        fun onEnter()
        fun onDismissKeyboard()
    }

    private data class PlacedKey(
        val spec: KeySpec,
        val rect: RectF,
    )

    private enum class GestureMode {
        TAP,
        SWIPE,
        OPENMOA_DRAG,
        SPACE_TRACKPAD,
        BACKSPACE_DRAG,
    }

    private data class ActiveStroke(
        val pointerId: Int,
        val startKey: PlacedKey,
        val downX: Float,
        val downY: Float,
        var lastX: Float,
        var lastY: Float,
        var mode: GestureMode = GestureMode.TAP,
        var committedEarly: Boolean = false,
        val swipeKeys: MutableList<String> = mutableListOf(),
        val moaDirs: MutableList<String> = mutableListOf(),
        var anchorX: Float = downX,
        var anchorY: Float = downY,
        var deleteWords: Int = 0,
    )

    var listener: Listener? = null

    private var alphaRows: List<List<KeySpec>> = emptyList()
    private var showNumberRow: Boolean = false
    private var splitMode: Boolean = false
    private var oneHandMode: Int = 0 // 0=full, -1=left, 1=right
    private var sizeTier: SizeTier = SizeTier.PHONE
    private var activeLayoutId: String = "dubeolsik"
    private var shiftState: ShiftState = ShiftState.OFF
    private var symbolLayer: SymbolLayer = SymbolLayer.ALPHA
    private var hapticsEnabled: Boolean = true
    private var showFlickSubLabels: Boolean = true
    private var swipeEnabled: Boolean = true
    private var heightMultiplier: Float = 1.0f
    private var lastShiftTapMs: Long = 0L

    private val placedKeys = mutableListOf<PlacedKey>()
    private val strokes = linkedMapOf<Int, ActiveStroke>()
    private val swipeTrail = Path()
    private var showTrail = false

    private val handler = Handler(Looper.getMainLooper())
    private var backspaceRepeating = false
    private val backspaceRepeatRunnable = object : Runnable {
        override fun run() {
            if (!backspaceRepeating) return
            listener?.onBackspace()
            handler.postDelayed(this, 75L)
        }
    }
    private val globeLongPressRunnable = Runnable {
        if (strokes.values.any { it.startKey.spec.role == "globe" && !it.committedEarly }) {
            strokes.values.filter { it.startKey.spec.role == "globe" }.forEach { it.committedEarly = true }
            listener?.onGlobeLongPress()
        }
    }

    private val keyPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val shadowPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
    }
    private val subPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.RIGHT
    }
    private val popupPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val trailGlowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val trailCorePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }

    private val scratchRect = RectF()

    fun configure(
        keyRows: List<List<KeySpec>>,
        layoutId: String,
        shift: ShiftState,
        symbols: SymbolLayer,
        numberRow: Boolean,
        split: Boolean,
        oneHand: Int,
        tier: SizeTier,
        haptics: Boolean = true,
        flickSubs: Boolean = true,
        swipe: Boolean = true,
        heightScale: Float = 1.0f,
    ) {
        alphaRows = keyRows
        activeLayoutId = layoutId
        shiftState = shift
        symbolLayer = symbols
        showNumberRow = numberRow && symbols == SymbolLayer.ALPHA
        splitMode = split
        oneHandMode = oneHand
        sizeTier = tier
        hapticsEnabled = haptics
        showFlickSubLabels = flickSubs
        swipeEnabled = swipe
        heightMultiplier = heightScale.coerceIn(0.8f, 1.25f)
        layoutKeys(width, height)
        requestLayout()
        invalidate()
    }

    private fun activeMainRows(): List<List<KeySpec>> = when (symbolLayer) {
        SymbolLayer.ALPHA -> alphaRows
        SymbolLayer.NUM_SYM -> listOf(
            listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "0").map { KeySpec(it, it, "", 1f, "sym") },
            listOf("-", "/", ":", ";", "(", ")", "₩", "&", "@", "\"").map { KeySpec(it, it, "", 1f, "sym") },
            listOf(
                KeySpec("MORE_SYM", "#+=", "", 1.5f, "sym_toggle"),
                KeySpec(".", ".", "", 1.1f, "sym"),
                KeySpec(",", ",", "", 1.1f, "sym"),
                KeySpec("?", "?", "", 1.1f, "sym"),
                KeySpec("!", "!", "", 1.1f, "sym"),
                KeySpec("'", "'", "", 1.1f, "sym"),
                KeySpec("Backspace", "⌫", "", 1.5f, "action"),
            ),
        )
        SymbolLayer.MORE_SYM -> listOf(
            listOf("[", "]", "{", "}", "#", "%", "^", "*", "+", "=").map { KeySpec(it, it, "", 1f, "sym") },
            listOf("_", "\\", "|", "~", "<", ">", "€", "£", "¥", "•").map { KeySpec(it, it, "", 1f, "sym") },
            listOf(
                KeySpec("NUM_SYM", "123", "", 1.5f, "sym_toggle"),
                KeySpec(".", ".", "", 1.1f, "sym"),
                KeySpec(",", ",", "", 1.1f, "sym"),
                KeySpec("?", "?", "", 1.1f, "sym"),
                KeySpec("!", "!", "", 1.1f, "sym"),
                KeySpec("'", "'", "", 1.1f, "sym"),
                KeySpec("Backspace", "⌫", "", 1.5f, "action"),
            ),
        )
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = MeasureSpec.getSize(widthMeasureSpec)
        val main = activeMainRows()
        val totalRows = main.size + (if (showNumberRow) 1 else 0) + 1
        val rowHeight = when (sizeTier) {
            SizeTier.TABLET -> dp(56f)
            SizeTier.MEDIUM -> dp(52f)
            SizeTier.PHONE -> dp(48f)
        } * heightMultiplier
        val desiredH = (totalRows * rowHeight + dp(18f)).toInt()
        setMeasuredDimension(w, resolveSize(desiredH, heightMeasureSpec))
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        layoutKeys(w, h)
    }

    private fun layoutKeys(viewW: Int, viewH: Int) {
        placedKeys.clear()
        val main = activeMainRows()
        if (viewW <= 0 || viewH <= 0 || main.isEmpty()) return

        val padX = dp(6f)
        val padY = dp(7f)
        val gapX = dp(6f)
        val gapY = dp(8f)

        val isTablet = sizeTier == SizeTier.TABLET
        val isCompactKeypad = symbolLayer == SymbolLayer.ALPHA && main.all { it.size <= 4 }
        val isSplit = splitMode && isTablet && !isCompactKeypad

        val allRows = mutableListOf<List<KeySpec>>()
        if (showNumberRow) {
            allRows.add("1234567890".map { KeySpec(it.toString(), it.toString(), "", 1f, "sym") })
        }

        main.forEachIndexed { idx, row ->
            if (symbolLayer == SymbolLayer.ALPHA && !isCompactKeypad && idx == main.lastIndex) {
                val shiftLabel = if (shiftState == ShiftState.CAPS_LOCK) "⇪" else "⇧"
                val augmented = mutableListOf<KeySpec>()
                augmented.add(KeySpec("Shift", shiftLabel, "", 1.5f, "mod"))
                augmented.addAll(row)
                if (isTablet) {
                    augmented.add(KeySpec("Shift", shiftLabel, "", 1.2f, "mod"))
                }
                augmented.add(KeySpec("Backspace", "⌫", "", 1.5f, "action"))
                allRows.add(augmented)
            } else {
                allRows.add(row)
            }
        }

        // Bottom row (iPhone / iPadOS geometry)
        val symLabel = if (symbolLayer == SymbolLayer.ALPHA) "?123" else "ABC"
        val bottomRow = mutableListOf<KeySpec>()
        if (isSplit) {
            bottomRow.add(KeySpec("SYM_ROOT", symLabel, "", 1.3f, "sym_toggle"))
            bottomRow.add(KeySpec("Globe", "🌐", "", 1.1f, "globe"))
            bottomRow.add(KeySpec(" ", "Space", "", 2.4f, "space"))
            // Right island starts at index 3
            bottomRow.add(KeySpec(" ", "Space", "", 2.2f, "space"))
            bottomRow.add(KeySpec(",", ",", "", 0.9f, "sym"))
            bottomRow.add(KeySpec(".", ".", "", 0.9f, "sym"))
            bottomRow.add(KeySpec("Enter", "↵", "", 1.3f, "enter"))
            bottomRow.add(KeySpec("Dismiss", "⌄", "", 1.0f, "dismiss"))
        } else {
            bottomRow.add(KeySpec("SYM_ROOT", symLabel, "", 1.3f, "sym_toggle"))
            bottomRow.add(KeySpec("Globe", "🌐", "", 1.1f, "globe"))
            if (isCompactKeypad) {
                bottomRow.add(KeySpec("Backspace", "⌫", "", 1.2f, "action"))
            } else {
                bottomRow.add(KeySpec(",", ",", "", 0.9f, "sym"))
            }
            bottomRow.add(KeySpec(" ", "Space", "", 4.2f, "space"))
            bottomRow.add(KeySpec(".", ".", "", 0.9f, "sym"))
            bottomRow.add(KeySpec("Enter", "↵", "", 1.4f, "enter"))
            if (isTablet) {
                bottomRow.add(KeySpec("Dismiss", "⌄", "", 1.1f, "dismiss"))
            }
        }
        allRows.add(bottomRow)

        val rowCount = allRows.size
        val availH = (viewH - padY * 2 - gapY * (rowCount - 1)).coerceAtLeast(1f)
        val rowH = availH / rowCount

        if (isSplit) {
            // Ergonomic left & right thumb islands anchored near left/right edges (max 400dp each)
            val edgeMargin = dp(12f)
            val islandW = min((viewW - edgeMargin * 2) * 0.43f, dp(400f))
            val leftStart = edgeMargin
            val rightStart = viewW - edgeMargin - islandW

            allRows.forEachIndexed { rIdx, row ->
                val top = padY + rIdx * (rowH + gapY)
                val splitIdx = if (rIdx == allRows.lastIndex) 3 else (row.size + 1) / 2
                placeSpan(row.subList(0, splitIdx), leftStart, islandW, top, rowH, gapX)
                placeSpan(row.subList(splitIdx, row.size), rightStart, islandW, top, rowH, gapX)
            }
            return
        }

        // Docked / One-Hand ergonomic width capping (max 980dp centered on wide tablets/Waydroid)
        val usableW = when (oneHandMode) {
            -1, 1 -> min(viewW * 0.78f, dp(520f))
            else -> if (isTablet) min(viewW.toFloat(), dp(980f)) else viewW.toFloat()
        }
        val originX = when (oneHandMode) {
            -1 -> 0f
            1 -> viewW - usableW
            else -> (viewW - usableW) * 0.5f
        }

        val isQwertyStagger =
            symbolLayer == SymbolLayer.ALPHA &&
                !isCompactKeypad &&
                main.size >= 3 &&
                main[0].size == 10 &&
                main[1].size == 9
        val secondAlphaRowIndex = (if (showNumberRow) 1 else 0) + 1

        allRows.forEachIndexed { rIdx, row ->
            val top = padY + rIdx * (rowH + gapY)
            val staggerInset = if (isQwertyStagger && rIdx == secondAlphaRowIndex) {
                (usableW - padX * 2) * 0.045f
            } else {
                0f
            }
            placeSpan(
                row,
                originX + padX + staggerInset,
                (usableW - padX * 2 - staggerInset * 2).coerceAtLeast(1f),
                top,
                rowH,
                gapX,
            )
        }
    }

    private fun placeSpan(
        row: List<KeySpec>,
        startX: Float,
        spanW: Float,
        top: Float,
        rowH: Float,
        gapX: Float,
    ) {
        if (row.isEmpty()) return
        val totalWeight = row.sumOf { it.weight.toDouble() }.toFloat().coerceAtLeast(1f)
        val netKeysW = (spanW - gapX * (row.size - 1).coerceAtLeast(0)).coerceAtLeast(1f)
        var curX = startX
        for (spec in row) {
            val kw = netKeysW * (spec.weight / totalWeight)
            placedKeys.add(PlacedKey(spec, RectF(curX, top, curX + kw, top + rowH)))
            curX += kw + gapX
        }
    }

    private fun isDarkTheme(): Boolean =
        (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES

    override fun onDraw(canvas: Canvas) {
        val dark = isDarkTheme()
        val trayBg = Color.parseColor(if (dark) "#1C1C1E" else "#D1D5DB")
        val keyBg = Color.parseColor(if (dark) "#464649" else "#FFFFFF")
        val keyPressedBg = Color.parseColor(if (dark) "#5E5E63" else "#E5E7EB")
        val modBg = Color.parseColor(if (dark) "#2C2C2E" else "#ADB3BC")
        val modActiveBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")
        val shadowBg = Color.parseColor(if (dark) "#101012" else "#8E939B")
        val enterBg = Color.parseColor(if (dark) "#0A84FF" else "#007AFF")
        val inkColor = Color.parseColor(if (dark) "#F9FAFB" else "#111827")
        val subColor = Color.parseColor(if (dark) "#A1A1AA" else "#6B7280")

        canvas.drawColor(trayBg)

        val radius = dp(6f)
        val bevel = dp(1.5f)
        val pressedKeys = strokes.values.map { it.startKey }.toSet()

        subPaint.textSize = sp(11f)

        for (pk in placedKeys) {
            val isPressed = pk in pressedKeys
            val isShiftActive = pk.spec.role == "mod" && shiftState != ShiftState.OFF
            val isUtility = pk.spec.role in setOf("mod", "action", "globe", "sym_toggle", "dismiss")

            scratchRect.set(pk.rect.left, pk.rect.top + bevel, pk.rect.right, pk.rect.bottom + bevel)
            shadowPaint.color = shadowBg
            canvas.drawRoundRect(scratchRect, radius, radius, shadowPaint)

            keyPaint.color = when {
                pk.spec.role == "enter" -> enterBg
                isShiftActive -> modActiveBg
                isPressed -> keyPressedBg
                isUtility -> modBg
                else -> keyBg
            }
            canvas.drawRoundRect(pk.rect, radius, radius, keyPaint)

            if (showFlickSubLabels && pk.spec.sub.isNotEmpty() && pk.spec.role == "char") {
                subPaint.color = subColor
                canvas.drawText(
                    pk.spec.sub,
                    pk.rect.right - dp(5f),
                    pk.rect.top + dp(13f),
                    subPaint,
                )
            }

            textPaint.color = if (pk.spec.role == "enter" || isShiftActive) Color.WHITE else inkColor
            textPaint.textSize = when {
                pk.spec.label.length >= 4 -> sp(13f)
                pk.spec.label.length == 3 -> sp(14f)
                else -> sp(if (sizeTier == SizeTier.PHONE) 18f else 19f)
            }
            val fm = textPaint.fontMetrics
            val baseline = pk.rect.centerY() - (fm.ascent + fm.descent) * 0.5f
            canvas.drawText(pk.spec.label, pk.rect.centerX(), baseline, textPaint)
        }

        if (showTrail) {
            trailGlowPaint.color = Color.argb(95, 10, 132, 255)
            trailGlowPaint.strokeWidth = dp(10f)
            canvas.drawPath(swipeTrail, trailGlowPaint)

            trailCorePaint.color = Color.parseColor(if (dark) "#4DA3FF" else "#007AFF")
            trailCorePaint.strokeWidth = dp(4f)
            canvas.drawPath(swipeTrail, trailCorePaint)
        }

        // Phone floating key-press magnifier popup
        if (sizeTier == SizeTier.PHONE) {
            for (stroke in strokes.values) {
                if (stroke.mode != GestureMode.TAP || stroke.committedEarly) continue
                val pk = stroke.startKey
                if (pk.spec.role != "char" && pk.spec.role != "sym") continue
                val popW = pk.rect.width() * 1.35f
                val popH = pk.rect.height() * 1.15f
                val left = (pk.rect.centerX() - popW * 0.5f).coerceIn(dp(2f), width - popW - dp(2f))
                val top = (pk.rect.top - popH - dp(6f)).coerceAtLeast(dp(2f))
                scratchRect.set(left, top, left + popW, top + popH)

                shadowPaint.color = shadowBg
                canvas.drawRoundRect(
                    RectF(scratchRect.left, scratchRect.top + bevel, scratchRect.right, scratchRect.bottom + bevel),
                    dp(8f),
                    dp(8f),
                    shadowPaint,
                )
                popupPaint.color = keyBg
                canvas.drawRoundRect(scratchRect, dp(8f), dp(8f), popupPaint)

                textPaint.color = inkColor
                textPaint.textSize = sp(24f)
                val fm = textPaint.fontMetrics
                val baseline = scratchRect.centerY() - (fm.ascent + fm.descent) * 0.5f
                canvas.drawText(pk.spec.label, scratchRect.centerX(), baseline, textPaint)
            }
        }
    }

    private fun hitKey(x: Float, y: Float): PlacedKey? =
        placedKeys.firstOrNull { it.rect.contains(x, y) }
            ?: placedKeys.minByOrNull { hypot(x - it.rect.centerX(), y - it.rect.centerY()) }

    private fun classifyDir(dx: Float, dy: Float): String? {
        if (dx * dx + dy * dy < dp(18f) * dp(18f)) return null
        val deg = Math.toDegrees(atan2(dy.toDouble(), dx.toDouble()))
        return when {
            deg >= -22.5 && deg < 22.5 -> "R"
            deg >= 22.5 && deg < 67.5 -> "DR"
            deg >= 67.5 && deg < 112.5 -> "D"
            deg >= 112.5 && deg < 157.5 -> "DL"
            deg >= 157.5 || deg < -157.5 -> "L"
            deg >= -157.5 && deg < -112.5 -> "UL"
            deg >= -112.5 && deg < -67.5 -> "U"
            else -> "UR"
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val actionIndex = event.actionIndex
        val pointerId = event.getPointerId(actionIndex)

        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val x = event.getX(actionIndex)
                val y = event.getY(actionIndex)
                // Strict rect hit inside tray margins so dead-space clicks don't fire random keys
                val hit = placedKeys.firstOrNull { it.rect.contains(x, y) } ?: hitKey(x, y) ?: return true

                if (hapticsEnabled) {
                    performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                }

                if (strokes.values.any { it.mode == GestureMode.SPACE_TRACKPAD }) {
                    invalidate()
                    return true
                }

                // 4-slot multi-touch rollover: commit earlier pending char/sym tap immediately
                if (hit.spec.role == "char" || hit.spec.role == "sym") {
                    for (prev in strokes.values) {
                        if (!prev.committedEarly && prev.mode == GestureMode.TAP) {
                            when (prev.startKey.spec.role) {
                                "char" -> {
                                    prev.committedEarly = true
                                    listener?.onKeyToken(prev.startKey.spec.token)
                                }
                                "sym" -> {
                                    prev.committedEarly = true
                                    listener?.onLiteralText(prev.startKey.spec.token)
                                }
                            }
                        }
                    }
                }
                if (strokes.size >= 4) {
                    val oldest = strokes.keys.firstOrNull()
                    if (oldest != null) strokes.remove(oldest)
                }

                val stroke = ActiveStroke(pointerId, hit, x, y, x, y)
                if (hit.spec.role == "char") {
                    stroke.swipeKeys.add(hit.spec.token)
                }
                strokes[pointerId] = stroke

                if (hit.spec.role == "action" && hit.spec.token == "Backspace") {
                    backspaceRepeating = true
                    handler.removeCallbacks(backspaceRepeatRunnable)
                    handler.postDelayed(backspaceRepeatRunnable, 380L)
                } else if (hit.spec.role == "globe") {
                    handler.removeCallbacks(globeLongPressRunnable)
                    handler.postDelayed(globeLongPressRunnable, 420L)
                }
                invalidate()
            }

            MotionEvent.ACTION_MOVE -> {
                for (i in 0 until event.pointerCount) {
                    val pid = event.getPointerId(i)
                    val stroke = strokes[pid] ?: continue
                    val x = event.getX(i)
                    val y = event.getY(i)
                    stroke.lastX = x
                    stroke.lastY = y

                    val dxTotal = x - stroke.downX
                    val dyTotal = y - stroke.downY
                    val role = stroke.startKey.spec.role

                    when {
                        role == "space" -> {
                            val stepPx = dp(14f)
                            if (stroke.mode == GestureMode.TAP && abs(dxTotal) >= stepPx) {
                                stroke.mode = GestureMode.SPACE_TRACKPAD
                                stroke.anchorX = x
                            }
                            if (stroke.mode == GestureMode.SPACE_TRACKPAD) {
                                val steps = ((x - stroke.anchorX) / stepPx).toInt()
                                if (steps != 0) {
                                    stroke.anchorX += steps * stepPx
                                    listener?.onCursorMove(steps, event.pointerCount >= 2)
                                }
                            }
                        }

                        role == "action" && stroke.startKey.spec.token == "Backspace" -> {
                            val wordStep = dp(24f)
                            if (stroke.mode == GestureMode.TAP && dxTotal <= -wordStep) {
                                stroke.mode = GestureMode.BACKSPACE_DRAG
                                backspaceRepeating = false
                                handler.removeCallbacks(backspaceRepeatRunnable)
                            }
                            if (stroke.mode == GestureMode.BACKSPACE_DRAG) {
                                val words = ((-dxTotal) / wordStep).toInt().coerceIn(0, 12)
                                if (words != stroke.deleteWords) {
                                    stroke.deleteWords = words
                                    listener?.onDeletePreview(words)
                                }
                            }
                        }

                        role == "char" && activeLayoutId == "openmoa" && symbolLayer == SymbolLayer.ALPHA && !stroke.committedEarly -> {
                            val dir = classifyDir(x - stroke.anchorX, y - stroke.anchorY)
                            if (dir != null && stroke.moaDirs.lastOrNull() != dir) {
                                stroke.mode = GestureMode.OPENMOA_DRAG
                                stroke.moaDirs.add(dir)
                                stroke.anchorX = x
                                stroke.anchorY = y
                            }
                        }

                        role == "char" && swipeEnabled && symbolLayer == SymbolLayer.ALPHA && !stroke.committedEarly -> {
                            val curKey = placedKeys.firstOrNull { it.rect.contains(x, y) }
                            if (curKey != null && curKey.spec.role == "char" && curKey.spec.token != stroke.swipeKeys.lastOrNull()) {
                                val dist = hypot(dxTotal, dyTotal)
                                if (dist >= dp(20f)) {
                                    if (stroke.mode != GestureMode.SWIPE) {
                                        stroke.mode = GestureMode.SWIPE
                                        swipeTrail.reset()
                                        swipeTrail.moveTo(stroke.downX, stroke.downY)
                                        showTrail = true
                                    }
                                    stroke.swipeKeys.add(curKey.spec.token)
                                }
                            }
                            if (stroke.mode == GestureMode.SWIPE) {
                                swipeTrail.lineTo(x, y)
                            }
                        }
                    }
                }
                invalidate()
            }

            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val stroke = strokes.remove(pointerId)
                if (stroke != null) {
                    finishStroke(stroke)
                }
                if (strokes.isEmpty()) {
                    stopTimers()
                    showTrail = false
                    swipeTrail.reset()
                }
                invalidate()
            }

            MotionEvent.ACTION_CANCEL -> {
                strokes.clear()
                stopTimers()
                showTrail = false
                swipeTrail.reset()
                listener?.onDeletePreview(0)
                invalidate()
            }
        }
        return true
    }

    private fun finishStroke(stroke: ActiveStroke) {
        if (stroke.startKey.spec.role == "action" && stroke.startKey.spec.token == "Backspace") {
            backspaceRepeating = false
            handler.removeCallbacks(backspaceRepeatRunnable)
        } else if (stroke.startKey.spec.role == "globe") {
            handler.removeCallbacks(globeLongPressRunnable)
        }
        if (stroke.committedEarly) return

        val dx = stroke.lastX - stroke.downX
        val dy = stroke.lastY - stroke.downY
        val spec = stroke.startKey.spec

        when (stroke.mode) {
            GestureMode.SPACE_TRACKPAD -> return
            GestureMode.BACKSPACE_DRAG -> {
                listener?.onDeletePreview(0)
                if (stroke.deleteWords > 0) {
                    listener?.onDeleteWords(stroke.deleteWords)
                }
                return
            }
            GestureMode.OPENMOA_DRAG -> {
                if (stroke.moaDirs.isNotEmpty()) {
                    listener?.onOpenMoaDrag(spec.token, stroke.moaDirs.joinToString(","))
                    return
                }
            }
            GestureMode.SWIPE -> {
                val isShortUpFlick =
                    dy < -dp(24f) &&
                        abs(dy) > abs(dx) * 1.6f &&
                        stroke.swipeKeys.size <= 2 &&
                        hypot(dx, dy) < dp(68f)
                if (isShortUpFlick && spec.role == "char") {
                    if (activeLayoutId == "cheonjiin-flick" || activeLayoutId == "naratgul-flick") {
                        listener?.onKeyToken("${spec.token}^")
                        return
                    } else if (spec.sub.isNotEmpty()) {
                        listener?.onLiteralText(spec.sub)
                        return
                    }
                }
                if (stroke.swipeKeys.size >= 2) {
                    listener?.onSwipe(stroke.swipeKeys.joinToString(""))
                    return
                }
            }
            GestureMode.TAP -> Unit
        }

        when (spec.role) {
            "mod" -> {
                val now = System.currentTimeMillis()
                val next = when (shiftState) {
                    ShiftState.OFF -> ShiftState.ONCE
                    ShiftState.ONCE -> if (now - lastShiftTapMs <= 320L) ShiftState.CAPS_LOCK else ShiftState.OFF
                    ShiftState.CAPS_LOCK -> ShiftState.OFF
                }
                lastShiftTapMs = now
                shiftState = next
                listener?.onShiftChanged(next)
            }
            "sym_toggle" -> {
                val next = when (spec.token) {
                    "SYM_ROOT" -> if (symbolLayer == SymbolLayer.ALPHA) SymbolLayer.NUM_SYM else SymbolLayer.ALPHA
                    "MORE_SYM" -> SymbolLayer.MORE_SYM
                    "NUM_SYM" -> SymbolLayer.NUM_SYM
                    else -> SymbolLayer.ALPHA
                }
                symbolLayer = next
                listener?.onSymbolLayerChanged(next)
            }
            "sym" -> listener?.onLiteralText(spec.token)
            "action" -> if (spec.token == "Backspace") listener?.onBackspace()
            "globe" -> listener?.onGlobeTap()
            "enter" -> listener?.onEnter()
            "dismiss" -> listener?.onDismissKeyboard()
            "space" -> listener?.onKeyToken(" ")
            "char" -> {
                val isFlickUp = dy < -dp(24f) && abs(dy) > abs(dx) * 1.3f
                val isFlickDown = dy > dp(24f) && abs(dy) > abs(dx) * 1.3f
                if (isFlickUp && (activeLayoutId == "cheonjiin-flick" || activeLayoutId == "naratgul-flick")) {
                    listener?.onKeyToken("${spec.token}^")
                } else if (isFlickDown && (activeLayoutId == "cheonjiin-flick" || activeLayoutId == "naratgul-flick")) {
                    listener?.onKeyToken("${spec.token}_")
                } else if (isFlickUp && spec.sub.isNotEmpty()) {
                    listener?.onLiteralText(spec.sub)
                } else {
                    listener?.onKeyToken(spec.token)
                }
            }
        }
    }

    private fun stopTimers() {
        backspaceRepeating = false
        handler.removeCallbacks(backspaceRepeatRunnable)
        handler.removeCallbacks(globeLongPressRunnable)
    }

    private fun dp(v: Float): Float =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, resources.displayMetrics)

    private fun sp(v: Float): Float =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, v, resources.displayMetrics)
}
