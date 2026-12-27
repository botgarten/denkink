package app.denkink

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.widget.Toast
import dev.rune.RuneActivity
import dev.rune.RuneShareProvider
import java.io.File
import java.lang.ref.WeakReference
import kotlin.concurrent.thread

/** Everything is in the library. This only hands it what it cannot reach by itself. */
class DenkinkActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        useContext(applicationContext)
        here = WeakReference(this)
        // The paper goes on below the system's buttons, without a bar of another color.
        window.isStatusBarContrastEnforced = false
        window.isNavigationBarContrastEnforced = false
    }

    /** For the network, which asks the system for the servers of names. Only the first call counts. */
    private external fun useContext(context: Context)

    /** The app cannot be seen for a while. */
    private external fun away(now: Boolean)

    override fun onStart() {
        super.onStart()
        away(false)
        Eye.away(applicationContext, false)
    }

    override fun onStop() {
        away(true)
        Eye.away(applicationContext, true)
        super.onStop()
    }

    /** What the person has said to a question of the system: 0 for the microphone, 1 for the camera. */
    private external fun answered(what: Int, yes: Boolean)

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        val what = requestCode - ASKS
        if (what !in DEVICES.indices) return super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        answered(what, grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED)
    }

    /** The camera app has taken a photo, or the person did not want one after all. */
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode != SHOT) return super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK) {
            Shots.file(this).delete()
            return
        }
        thread {
            val to = File(File(filesDir, "Denkink/came").apply { mkdirs() }, "Photo.jpg")
            if (runCatching { Shots.keep(this, to) }.isFailure) to.delete()
            Shots.file(this).delete()
            // Also if it is not there: then the library says so.
            runOnUiThread { if (!isDestroyed) runeView.handleOpenUrl("denkink://came/${to.name}") }
        }
    }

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
        /** Whoever can open a sheet. */
        private var here = WeakReference<DenkinkActivity>(null)

        private const val ASKS = 7300
        private const val SHOT = 7310
        private val DEVICES = arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA)

        /** Whether the app may use the microphone or the camera. The answer comes later, see `answered`. */
        @JvmStatic
        fun ask(what: Int): Boolean {
            val activity = here.get()?.takeIf { !it.isDestroyed } ?: return false
            val known = activity.checkSelfPermission(DEVICES[what]) == PackageManager.PERMISSION_GRANTED
            activity.runOnUiThread {
                if (known) activity.answered(what, true) else activity.requestPermissions(arrayOf(DEVICES[what]), ASKS + what)
            }
            return true
        }

        /**
         * Sends one of our files. Android does not know them, and would tell other apps that they are just bytes. With
         * a type of their own they are not called "bin", and only Denkink opens them. False: nobody can do that now.
         */
        @JvmStatic
        fun send(path: String): Boolean {
            val activity = here.get()?.takeIf { !it.isDestroyed } ?: return false
            val file = File(path)
            val type = "application/vnd.denkink." + if (file.extension == "denkink") "invitation" else "drawing"
            val shared = RuneShareProvider.registerFile(activity, path, file.name, type)
            val what = Intent(Intent.ACTION_SEND).setType(type)
                .putExtra(Intent.EXTRA_STREAM, shared.uri)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            what.clipData = ClipData.newRawUri(file.name, shared.uri)
            activity.runOnUiThread {
                runCatching { activity.startActivity(Intent.createChooser(what, file.nameWithoutExtension)) }
            }
            return true
        }

        /**
         * What another app has copied after `since`, in ms since 1970. Null: nothing. Pictures and files are only
         * taken over, as if they were shared, and the answer is empty. Otherwise it is the text. A picture of which
         * there is only the address is `PICTURE`.
         */
        @JvmStatic
        fun paste(since: Long): String? {
            val activity = here.get()?.takeIf { !it.isDestroyed } ?: return null
            val board = activity.getSystemService(ClipboardManager::class.java) ?: return null
            val about = board.primaryClipDescription ?: return null
            if (about.timestamp <= since) return null
            val clip = board.primaryClip ?: return null
            val items = (0 until clip.itemCount).map(clip::getItemAt)
            val files = items.mapNotNull { it.uri }.filter { it.scheme == "content" }
            if (files.isNotEmpty()) {
                activity.take(files)
                return ""
            }
            val text = items.mapNotNull { it.text?.toString() }.joinToString("\n")
            val picture = items.any { it.htmlText?.contains("<img", ignoreCase = true) == true }
            // Some browsers put a sign that stands for the picture in place of a text.
            if (picture && text.all { it.isWhitespace() || it == '\uFFFC' }) return PICTURE
            return text.ifBlank { null }
        }

        /** Lets the camera app take a photo. Denkink has to be allowed to use the camera for that. The number means nothing. */
        @JvmStatic
        fun photo(@Suppress("UNUSED_PARAMETER") n: Int): Boolean {
            val activity = here.get()?.takeIf { !it.isDestroyed } ?: return false
            val to = Shots.address(activity)
            val what = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
                .putExtra(MediaStore.EXTRA_OUTPUT, to)
                .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            what.clipData = ClipData.newRawUri(null, to)
            activity.runOnUiThread {
                runCatching { activity.startActivityForResult(what, SHOT) }.onFailure {
                    Toast.makeText(activity, "There is no app that can take a photo.", Toast.LENGTH_LONG).show()
                }
            }
            return true
        }

        private const val PICTURE = "\u0000picture"

        /** Shows the licenses. The number means nothing. */
        @JvmStatic
        fun notices(@Suppress("UNUSED_PARAMETER") n: Int): Boolean {
            val activity = here.get()?.takeIf { !it.isDestroyed } ?: return false
            activity.runOnUiThread { activity.startActivity(Intent(activity, Notices::class.java)) }
            return true
        }

        /** See `Sounds`. */
        @JvmStatic
        fun sounds(how: Int) = here.get()?.applicationContext?.let { Sounds.turn(it, how) } ?: false

        @JvmStatic
        fun clean(microphone: Int) = Sounds.clean(microphone)

        /** See `Eye`. 1: on. */
        @JvmStatic
        fun look(on: Int) = here.get()?.applicationContext?.let { Eye.turn(it, on == 1) } ?: false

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
