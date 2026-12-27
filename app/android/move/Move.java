package local.denkink;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.os.Bundle;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

/** All that is left of the app under its old name: a button that takes its drawings to the one under the new name. */
public class Move extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        int room = (int) (28 * getResources().getDisplayMetrics().density);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setGravity(Gravity.CENTER);
        page.setPadding(room, room, room, room);
        TextView words = new TextView(this);
        words.setTextSize(18);
        words.setText("Denkink has a new name inside of Android, so it is a new app now.\n\n"
                + "This takes your drawings, contacts and settings there. Nothing is deleted here.\n");
        TextView result = new TextView(this);
        result.setTextSize(16);
        Button go = new Button(this);
        go.setText("Move my drawings");
        go.setOnClickListener(v -> {
            try {
                startActivity(new Intent().setClassName("app.denkink", "app.denkink.Take"));
            } catch (ActivityNotFoundException | SecurityException e) {
                result.setText("\nThe new Denkink is not installed yet. Install it first, then press this again.");
            }
        });
        page.addView(words);
        page.addView(go);
        page.addView(result);
        setContentView(page);
    }
}
