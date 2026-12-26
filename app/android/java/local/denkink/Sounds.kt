package local.denkink

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.audiofx.AcousticEchoCanceler
import android.media.audiofx.AudioEffect
import android.media.audiofx.NoiseSuppressor
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.Looper

/** How the phone behaves while people talk. The sound itself is the business of the library. */
internal object Sounds {
    private const val LISTENS = 1
    private const val TALKS = 2

    /** What is worn, or lies beside one: it goes before the loudspeaker. */
    private val WORN = setOf(
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET,
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_HEARING_AID, 26, // TYPE_BLE_HEADSET, from Android 12 on
    )

    private var focus: AudioFocusRequest? = null
    private var follows: AudioDeviceCallback? = null
    private var effects: List<AudioEffect> = emptyList()
    private var line: WifiManager.WifiLock? = null

    /** 0: nobody says anything any more. 1: one listens. 2: one talks as well. */
    @Synchronized
    fun turn(context: Context, how: Int): Boolean {
        val audio = context.getSystemService(AudioManager::class.java) ?: return false
        effects.forEach { it.release() }
        effects = emptyList()
        follows?.let { audio.unregisterAudioDeviceCallback(it) }
        follows = null
        focus?.let { audio.abandonAudioFocusRequest(it) }
        focus = null
        // The radio sleeps between two packets to save power, and what somebody says would come up to a quarter of a
        // second late, all at once.
        line?.let { if (it.isHeld) it.release() }
        line = if (how == 0) null else runCatching {
            context.getSystemService(WifiManager::class.java)
                ?.createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "denkink:talk")?.apply { acquire() }
        }.getOrNull()
        if (how != TALKS) {
            if (audio.mode != AudioManager.MODE_NORMAL) {
                if (Build.VERSION.SDK_INT >= 31) audio.clearCommunicationDevice() else @Suppress("DEPRECATION") audio.isSpeakerphoneOn = false
                audio.mode = AudioManager.MODE_NORMAL
            }
            if (how != LISTENS) return true
        }
        // Music gets quieter, or waits while one talks.
        val talks = how == TALKS
        val kind = AudioAttributes.Builder()
            .setUsage(if (talks) AudioAttributes.USAGE_VOICE_COMMUNICATION else AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
        val gain = if (talks) AudioManager.AUDIOFOCUS_GAIN_TRANSIENT else AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK
        focus = AudioFocusRequest.Builder(gain).setAudioAttributes(kind).build().also { audio.requestAudioFocus(it) }
        if (talks) {
            audio.mode = AudioManager.MODE_IN_COMMUNICATION
            lead(audio)
            // Also when somebody plugs something in or takes it off.
            follows = object : AudioDeviceCallback() {
                override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) = lead(audio)
                override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) = lead(audio)
            }.also { audio.registerAudioDeviceCallback(it, Handler(Looper.getMainLooper())) }
        }
        return true
    }

    /** Nobody holds a phone to the ear on which they draw: without a headset it is the loudspeaker. */
    private fun lead(audio: AudioManager) {
        if (Build.VERSION.SDK_INT >= 31) {
            val all = audio.availableCommunicationDevices
            val to = all.firstOrNull { it.type in WORN } ?: all.firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER }
            if (to != null && to.id != audio.communicationDevice?.id) audio.setCommunicationDevice(to)
        } else {
            @Suppress("DEPRECATION")
            audio.isSpeakerphoneOn = audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).none { it.type in WORN }
        }
    }

    /** Takes the others out of what the microphone hears, and steady noise, where the system does not do it anyway. */
    @Synchronized
    fun clean(microphone: Int): Boolean {
        effects = listOfNotNull(AcousticEchoCanceler.create(microphone), NoiseSuppressor.create(microphone))
        return effects.map { runCatching { it.setEnabled(true) == AudioEffect.SUCCESS }.getOrDefault(false) }.any { it }
    }
}
