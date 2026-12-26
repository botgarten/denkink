package local.denkink

import android.content.Context
import android.os.Bundle
import dev.rune.RuneActivity

/** Everything is in the library. This only hands it what it cannot find by itself. */
class DenkinkActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        useContext(applicationContext)
    }

    /** For the network, which asks the system for the servers of names. Only the first call counts. */
    private external fun useContext(context: Context)
}
