package app.denkink

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.ParcelFileDescriptor
import java.io.File

/**
 * Where the camera app puts the one photo that it takes for Denkink. No other app can reach it: the address is only lent to
 * whoever is asked for a photo.
 */
class Shots : ContentProvider() {
    override fun onCreate() = true

    override fun getType(uri: Uri) = "image/jpeg"

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(context!!), ParcelFileDescriptor.parseMode(mode))

    override fun query(uri: Uri, columns: Array<out String>?, which: String?, args: Array<out String>?, order: String?): Cursor? = null

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, which: String?, args: Array<out String>?) = 0

    override fun update(uri: Uri, values: ContentValues?, which: String?, args: Array<out String>?) = 0

    companion object {
        /** The longer side, px. More is not seen on a canvas, and takes 200 MB of memory with some cameras. */
        private const val LONGEST = 2048

        fun file(context: Context) = File(context.cacheDir, "shot.jpg")

        fun address(context: Context): Uri = Uri.parse("content://${context.packageName}.shots/shot.jpg")

        /**
         * Writes it upright and small to a file of its own. Nothing goes along that the camera has noted, such as the place
         * where it was taken: others may see this drawing.
         */
        fun keep(context: Context, to: File) {
            val photo = ImageDecoder.decodeBitmap(ImageDecoder.createSource(file(context))) { decoder, about, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val by = LONGEST.toFloat() / maxOf(about.size.width, about.size.height)
                if (by < 1) {
                    val side = { v: Int -> maxOf(1, Math.round(v * by)) }
                    decoder.setTargetSize(side(about.size.width), side(about.size.height))
                }
            }
            to.outputStream().use { photo.compress(Bitmap.CompressFormat.JPEG, 88, it) }
            photo.recycle()
        }
    }
}
