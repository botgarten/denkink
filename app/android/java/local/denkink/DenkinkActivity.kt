package local.denkink

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import dev.rune.RuneActivity
import java.io.File
import kotlin.concurrent.thread

/** Everything is in the library. This only hands it what it cannot reach by itself. */
class DenkinkActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        useContext(applicationContext)
        // The paper goes on below the system's buttons, without a bar of another color.
        window.isStatusBarContrastEnforced = false
        window.isNavigationBarContrastEnforced = false
    }

    /** For the network, which asks the system for the servers of names. Only the first call counts. */
    private external fun useContext(context: Context)

    /** A drawing that was opened in another app. An invitation is a link, and goes on as one. */
    override fun dispatchViewIntent(intent: Intent?): Boolean {
        val uri = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.data
        if (uri == null || uri.scheme != "content" || isOld(intent)) return super.dispatchViewIntent(intent)
        take(listOf(uri))
        return true
    }

    /** Photos and drawings that another app shares. */
    override fun dispatchShareIntent(intent: Intent?): Boolean {
        if (intent == null || isOld(intent)) return false
        @Suppress("DEPRECATION")
        val all: List<Uri?> = when (intent.action) {
            Intent.ACTION_SEND -> listOf(intent.getParcelableExtra(Intent.EXTRA_STREAM))
            Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
            else -> emptyList()
        }
        val some = all.filterNotNull().filter { it.scheme == "content" }
        if (some.isEmpty()) return false
        take(some)
        return true
    }

    /** It was handled already, and comes again from the list of recent apps. */
    private fun isOld(intent: Intent) = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0

    /** Copies them to where the library looks for them, and tells it. See `desk.rs`. */
    private fun take(all: List<Uri>) = thread {
        val folder = File(filesDir, "Denkink/came").apply { mkdirs() }
        for (uri in all) {
            val name = nameOf(uri).ifEmpty { "picture" }
            val to = File(folder, name)
            val done = runCatching {
                contentResolver.openInputStream(uri)!!.use { from -> to.outputStream().use { from.copyTo(it) } }
            }
            if (done.isFailure) to.delete()
            // Also if it is not there: then the library says so.
            runOnUiThread { if (!isDestroyed) runeView.handleOpenUrl("denkink://came/$name") }
        }
    }

    /** Only what is harmless as the name of a file, and as a part of a link. */
    private fun nameOf(uri: Uri): String {
        val columns = arrayOf(OpenableColumns.DISPLAY_NAME)
        val name = runCatching {
            contentResolver.query(uri, columns, null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull() ?: uri.lastPathSegment.orEmpty()
        return name.map { if (it.isLetterOrDigit() || it in " .-_()") it else '_' }.joinToString("").trim('.', ' ').takeLast(80)
    }

    companion object {
        /** An emoji in the middle of a square, as ARGB, or null if the system's fonts do not have it. For the library. */
        @JvmStatic
        fun emoji(text: String, side: Int): IntArray? {
            val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
            if (!paint.hasGlyph(text)) return null
            paint.textSize = side.toFloat()
            paint.textSize = side * minOf(side / maxOf(paint.measureText(text), 1f), 0.8f)
            val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
            val middle = (side - paint.ascent() - paint.descent()) / 2
            Canvas(bitmap).drawText(text, (side - paint.measureText(text)) / 2, middle, paint)
            return IntArray(side * side).also {
                bitmap.getPixels(it, 0, side, 0, 0, side, side)
                bitmap.recycle()
            }
        }
    }
}
