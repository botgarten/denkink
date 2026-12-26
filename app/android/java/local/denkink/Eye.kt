package local.denkink

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics as Known
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.display.DisplayManager
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.util.Range
import android.view.Display
import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** The camera on the side of the screen. Each picture goes to the library at once, and none is kept. */
internal object Eye {
    /** What is open, and has to be closed again. */
    private class Open(val worker: HandlerThread, val reader: ImageReader) {
        var camera: CameraDevice? = null
        @Volatile var works = false
        @Volatile var closed = false
        val ready = CountDownLatch(1)

        fun close() {
            closed = true
            // Closing the camera ends all that it does. Nobody gets a picture after that.
            reader.setOnImageAvailableListener(null, null)
            camera?.close()
            worker.quitSafely()
            worker.join(1000)
            reader.close()
        }
    }

    private var open: Open? = null
    /** Somebody wants to be seen, whether the app can be seen at the moment or not. */
    private var wanted = false
    private var away = false

    /** For the library, which has the pictures only during the call. `quarters`: to be turned to the right. */
    private external fun saw(
        light: ByteBuffer, blue: ByteBuffer, red: ByteBuffer, row: Int, colorRow: Int, step: Int,
        width: Int, height: Int, quarters: Int,
    )

    /** Takes a moment, so not on the thread of the window. */
    @Synchronized
    fun turn(context: Context, on: Boolean): Boolean {
        wanted = on
        close()
        return !on || away || open(context)
    }

    /** Whoever looks at another app is not filmed. When they are back, it goes on. */
    fun away(context: Context, now: Boolean) = thread {
        synchronized(this) {
            if (away == now) return@synchronized
            away = now
            if (now) close() else if (wanted) open(context)
        }
    }

    private fun close() {
        open?.close()
        open = null
    }

    // Whoever calls this has asked before.
    @SuppressLint("MissingPermission")
    private fun open(context: Context): Boolean {
        val cameras = context.getSystemService(CameraManager::class.java) ?: return false
        val worker = HandlerThread("camera").apply { start() }
        val hands = Handler(worker.looper)
        val now = runCatching {
            val all = cameras.cameraIdList.map { it to cameras.getCameraCharacteristics(it) }
            val front = { known: Known -> known.get(Known.LENS_FACING) == Known.LENS_FACING_FRONT }
            val (id, known) = all.firstOrNull { front(it.second) } ?: all.first()
            val sizes = known.get(Known.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
            // The smallest one from which the square can be cut without making it larger.
            val size = sizes.filter { minOf(it.width, it.height) >= 480 }.minByOrNull { it.width * it.height } ?: sizes.first()
            val reader = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2)
            val now = Open(worker, reader)
            reader.setOnImageAvailableListener({ look(it, context, known, front(known)) }, hands)
            cameras.openCamera(id, object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) {
                    // Nobody has waited so long.
                    if (now.closed) return camera.close()
                    now.camera = camera
                    if (runCatching { film(camera, now, known, hands) }.isFailure) now.ready.countDown()
                }
                // Another app has taken it. The library notices that nothing comes any more.
                override fun onDisconnected(camera: CameraDevice) {
                    camera.close()
                    now.ready.countDown()
                }
                override fun onError(camera: CameraDevice, error: Int) = onDisconnected(camera)
            }, hands)
            now
        }.getOrElse {
            worker.quitSafely()
            return false
        }
        now.ready.await(5, TimeUnit.SECONDS)
        if (now.works) open = now else now.close()
        return now.works
    }

    private fun film(camera: CameraDevice, now: Open, known: Known, hands: Handler) {
        val to = now.reader.surface
        val how = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
            addTarget(to)
            // Not more pictures than are sent, and in the dark fewer.
            val rates = known.get(Known.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES).orEmpty().filter { it.upper >= 15 }
            rates.minWithOrNull(compareBy<Range<Int>> { it.upper }.thenBy { it.lower })
                ?.let { set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, it) }
        }.build()
        @Suppress("DEPRECATION")
        camera.createCaptureSession(listOf(to), object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) {
                now.works = runCatching { session.setRepeatingRequest(how, null, hands) }.isSuccess
                now.ready.countDown()
            }
            override fun onConfigureFailed(session: CameraCaptureSession) = now.ready.countDown()
        }, hands)
    }

    private fun look(reader: ImageReader, context: Context, known: Known, front: Boolean) {
        val image = runCatching { reader.acquireLatestImage() }.getOrNull() ?: return
        image.use {
            val display = context.getSystemService(DisplayManager::class.java)?.getDisplay(Display.DEFAULT_DISPLAY)
            val held = display?.rotation ?: 0
            val built = (known.get(Known.SENSOR_ORIENTATION) ?: 0) / 90
            val (light, blue, red) = it.planes
            saw(
                light.buffer, blue.buffer, red.buffer, light.rowStride, blue.rowStride, blue.pixelStride,
                it.width, it.height, (if (front) built + held else built - held + 4) % 4,
            )
        }
    }
}
