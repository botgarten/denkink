package app.denkink

import android.app.Activity
import android.graphics.Typeface
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.ListView
import android.widget.TextView

/** Who made what is in the app, and under which licenses. The texts are from `licenses.py`. */
class Notices : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val all = assets.open("licenses.txt").bufferedReader().use { it.readText() }
        // By paragraphs, of which the list only lays out those that are seen. Their lines are as long as the phone is wide.
        val parts = all.split(Regex("\n\\s*\n")).filter { it.isNotBlank() }
        val pt = resources.displayMetrics.density
        val list = ListView(this)
        list.divider = null
        list.clipToPadding = false
        list.isFastScrollEnabled = true
        list.setOnApplyWindowInsetsListener { v, insets ->
            val (side, top, end) = listOf(20 * pt, 0f, 24 * pt).map { it.toInt() }
            @Suppress("DEPRECATION")
            v.setPadding(
                side + insets.systemWindowInsetLeft, top + insets.systemWindowInsetTop,
                side + insets.systemWindowInsetRight, end + insets.systemWindowInsetBottom,
            )
            insets
        }
        list.adapter = object : BaseAdapter() {
            override fun getCount() = parts.size
            override fun getItem(i: Int) = parts[i]
            override fun getItemId(i: Int) = i.toLong()
            override fun isEnabled(i: Int) = false
            override fun getView(i: Int, old: View?, parent: ViewGroup): View {
                val view = old as? TextView ?: TextView(this@Notices)
                val begins = i == 0 || LINE.matches(parts[i - 1].trim())
                view.text = if (LINE.matches(parts[i].trim())) "" else joined(parts[i])
                view.textSize = 14f
                view.typeface = if (begins) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
                view.setPadding(0, ((if (begins) 20 else 10) * pt).toInt(), 0, 0)
                view.setTextColor(getColor(if (dark()) android.R.color.white else android.R.color.black))
                return view
            }
        }
        list.setBackgroundColor(getColor(if (dark()) android.R.color.black else android.R.color.white))
        setContentView(list)
    }

    private fun dark(): Boolean {
        val night = resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK
        return night == android.content.res.Configuration.UI_MODE_NIGHT_YES
    }

    /** Lines that are only broken because they were full go on. */
    private fun joined(part: String): String {
        val out = StringBuilder()
        var full = false
        for (line in part.lines()) {
            if (out.isNotEmpty()) out.append(if (full) ' ' else '\n')
            out.append(line.trim())
            full = line.length > 55
        }
        return out.toString()
    }

    private companion object {
        val LINE = Regex("-{20,}")
    }
}
